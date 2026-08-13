// Where autosaved documents live: the storage seam and the policy over it (`F3`).
//
// This is PERSISTENCE.md's layer D. Even the first OPFS autosave goes through
// the small `DocumentStore` interface rather than inline `navigator.storage`
// calls, because the interface is the seam a cloud backend later implements
// (§7.4) — sync-versus-local becomes a policy above it, not a rewrite below it.
//
// **Everything here moves opaque bytes keyed by `(documentId, revision)`.**
// What the bytes mean is `crate/src/persist`'s business and is never parsed
// here — layer C's rule, inherited by the layer under it. In particular the
// revision number in this file is the *store's* sequence, minted by the caller
// per lineage, and not the `HEAD` revision inside the bytes: the chrome cannot
// read that one without becoming a second parser, so it does not pretend to.
//
// There are no tests over this file, deliberately: the repo keeps logic in Rust
// where `pnpm test:core` covers it, and what lives here is DOM plumbing (OPFS,
// timers, Web Locks) plus policy thin enough to read.

/**
 * What kind of write produced a stored revision.
 *
 * The distinction is load-bearing twice: retention keeps the last
 * {@link RETAINED_AUTOSAVES} autosaves but only the last explicit save (P8),
 * and recovery triggers only when an *autosave* is newer than the last
 * explicit save — a document whose newest revision is the save itself has
 * nothing to recover.
 */
export type RevisionKind = "autosave" | "save";

/** What a caller states about a revision when writing it. */
export interface RevisionStamp {
  /**
   * The lineage this revision belongs to, as a filesystem-safe hex string:
   * the document's own id (§4.3.6), lowercase and undashed.
   *
   * **One lineage per document, however the document arrived** (`F3c`). The
   * id comes from the boundary's `documentId()` — sixteen bytes the caller
   * renders, never bytes this layer or `state.svelte.ts` parses out of a file
   * — so a file opened twice is one lineage here, its revisions continue
   * rather than restart, and the Web Lock two tabs contend for is the same
   * name. Until `F3c` an opened file was keyed by a surrogate minted at open
   * time and each of those was true of it in the negative.
   *
   * A surrogate is still what a caller with no answer uses — no core
   * attached, or a store index it could not read — because a lineage keyed by
   * a guess would collide with a real one.
   */
  readonly documentId: string;
  /** The store's own sequence: monotone per lineage, minted by the caller. */
  readonly revision: number;
  readonly kind: RevisionKind;
  /** The file name to offer if this revision is ever restored. */
  readonly name: string;
}

/** A stored revision as `list` reports it. */
export interface RevisionInfo extends RevisionStamp {
  /** Wall-clock write time in ms since the epoch; 0 when the backend lost it. */
  readonly savedAt: number;
  /** Stored size in bytes, so eviction can account for what removal frees. */
  readonly size: number;
}

// ---------------------------------------------------------------------------
// The lineage chain (`F8`)
// ---------------------------------------------------------------------------
//
// The chain the File menu renders, derived from the same `list()` result
// retention and recovery already read. **Lineage is a property of the store,
// not of the file** — the deliberate route this row took, written down here
// because the brief names it as the question to answer first.
//
// The `HEAD` chunk's `parent` field is designed as a hash of the parent
// revision's bytes (PERSISTENCE.md §7.2's content addressing), which needs a
// hasher. Computing one where the bytes are — SubtleCrypto here, or a hashing
// dependency in the crate — was refused twice over: a new Cargo dep is a D22
// decision, and a second hasher over the same bytes is a second identity rule
// to keep in step. What the store already knows at write time is enough: each
// revision lands under a `RevisionStamp` the caller minted, and the caller
// knows which stamp it was looking at when it did. So the lineage link below
// is derived from the store's own revision sequence, and `parent` in the file
// stays `NONE` — honest about being unrecorded — until §7.2's service work
// picks a hasher. What that costs against the file-carried design: a chain
// cannot follow a revision *file* handed over out of band (a mailed `.aurora`
// never lands in this store), and two lineages of one document in two stores
// cannot be told apart by content. Neither is reachable from the File menu
// this row ships; the day either is, the hasher lands in `Head::for_save`'s
// one constructor and every file written from then on carries it — the field
// has been there since F0 for exactly that (§4.3.6).

/**
 * The store revision `info` was written on top of: the newest revision the
 * store **still holds** with a lower number, or `null` when it holds none.
 *
 * Derived from the sequence alone, and number-aware: the store's revisions
 * are monotone per lineage, so "the newest held revision below *n*" is the
 * newest state of the lineage anyone can still point at. When retention has
 * evicted the revisions in between, this is *not* the revision the writer
 * actually saw — it is the nearest surviving ancestor, and the numeric gap
 * is what says so (`LineageNode.brokenBelow`). A derivation that pretended
 * the evicted middle never existed would render a chain the store cannot
 * back.
 *
 * Kind does not figure: a save written straight after a save descends from
 * it exactly as an autosave does. (An earlier draft skipped saves as parents
 * so links would outlive retention, and then had to invent a "restore"
 * detection to explain the gaps that rule created — a false positive on
 * every quick double-save. The eviction gap is the honest marker instead.)
 */
function parentOf(revisions: readonly RevisionInfo[], info: RevisionInfo): RevisionInfo | null {
  let best: RevisionInfo | null = null;
  for (const other of revisions) {
    if (other.documentId !== info.documentId || other.revision >= info.revision) continue;
    if (best === null || other.revision > best.revision) best = other;
  }
  return best;
}

/** One node of the lineage chain as the File menu renders it. */
export interface LineageNode {
  readonly info: RevisionInfo;
  /** The store revision this one descends from, or `null` for the root. */
  readonly parent: RevisionInfo | null;
  /**
   * Fork depth beside the chain's spine: `0` on the spine itself, deeper on
   * each branch that left it. Rendered as indentation, so a fork reads as a
   * fork rather than as two unrelated saves. **Always `0` today** — the
   * store's derivation produces a linear chain — and the field exists
   * because the render walk is fork-general for the row that makes one real
   * (named branches as design options, this row's D12 extension).
   */
  readonly depth: number;
  /**
   * Whether history the chain cannot show sits below this node: its parent
   * link skips evicted revisions, or it is the oldest revision the store
   * holds and older ones existed. Rendered as a gap marker, because a
   * missing ancestor is a normal case, not an error — retention evicts
   * oldest-first by design (P8), and the quota takes them too.
   */
  readonly brokenBelow: boolean;
}

/**
 * The document's stored revisions as a lineage chain, newest first.
 *
 * **Forks render; nothing produces one yet.** One writer per lineage (the
 * Web Lock) and a monotone counter make the store's chain linear by
 * construction, so today's walk is a list. It is still written fork-general
 * — children grouped by parent, branches indented by `depth` — because the
 * menu must not need reworking the day a second fork source exists, which is
 * this row's named extension (design options: two children of one revision,
 * compared and resolved by choosing).
 *
 * Broken chains render. Retention and quota eviction remove revisions from
 * the middle and the bottom of a lineage, so a node whose parent link skips
 * numbers — or the oldest held node, when earlier numbers existed — is
 * marked `brokenBelow` and walked as the root of what survives. A restore
 * (`state.svelte.ts`'s) is *not* specially marked: it writes an ordinary new
 * revision on top of the chain, which is exactly what "restore as a new
 * revision rather than overwriting history" means.
 */
export function lineageChain(
  revisions: readonly RevisionInfo[],
  documentId: string,
): LineageNode[] {
  const mine = revisions
    .filter((info) => info.documentId === documentId)
    .sort((a, b) => a.revision - b.revision);
  if (mine.length === 0) return [];

  // Children grouped by parent revision; the roots hang off `null`. Every
  // revision lands in exactly one group, so the walk below visits each once.
  const children = new Map<number | null, RevisionInfo[]>();
  const parents = new Map<number, RevisionInfo | null>();
  const broken = new Map<number, boolean>();
  for (const info of mine) {
    const parent = parentOf(mine, info);
    parents.set(info.revision, parent);
    // The gap test that makes eviction visible: numbers skipped between a
    // revision and its nearest surviving ancestor, or a lineage whose first
    // held number is not its first number.
    broken.set(
      info.revision,
      parent === null ? info.revision > 1 : info.revision - parent.revision > 1,
    );
    const key = parent === null ? null : parent.revision;
    const group = children.get(key);
    if (group === undefined) children.set(key, [info]);
    else group.push(info);
  }

  // Depth-first from the roots, then reversed so the list reads newest-
  // first. The newest child continues the spine (same depth) and is visited
  // last, so branches sit between a node and its spine child in the output —
  // which is beside their parent once reversed.
  const out: LineageNode[] = [];
  const visit = (info: RevisionInfo, depth: number) => {
    const kids = children.get(info.revision) ?? [];
    out.push({
      info,
      parent: parents.get(info.revision) ?? null,
      depth,
      brokenBelow: broken.get(info.revision) ?? false,
    });
    for (const child of kids.slice(0, -1)) visit(child, depth + 1);
    const spine = kids[kids.length - 1];
    if (spine !== undefined) visit(spine, depth);
  };
  for (const root of children.get(null) ?? []) visit(root, 0);
  return out.reverse();
}

export interface StorageEstimate {
  readonly usage: number;
  readonly quota: number;
}

/**
 * Bytes a storage backend will take: a view over a plain `ArrayBuffer`.
 *
 * Spelled out for the same reason `state.svelte.ts`'s `DocumentBytes` is: a
 * view straight over wasm memory types as `Uint8Array<ArrayBufferLike>`, which
 * the DOM's write sinks refuse, and the copy that fixes the type is wanted
 * anyway — the module's next allocation invalidates the view, and every write
 * here is `await`ed.
 */
export type StoredBytes = Uint8Array<ArrayBuffer>;

/**
 * Somewhere document revisions can be kept: the cloud seam (§3D, §7.4).
 *
 * Five methods, and a future backend implements the same five. `estimate` is
 * part of the interface rather than an inline `navigator.storage.estimate`
 * call in the policy layer for the same reason the other four exist: how much
 * room a backend has is the backend's question, and `null` is an honest "no
 * idea", which the quota policy treats as "do not evict".
 */
export interface DocumentStore {
  /** Every stored revision of every document. Order is not meaningful. */
  list(): Promise<RevisionInfo[]>;
  /** The bytes of one revision. Rejects when it does not exist. */
  read(documentId: string, revision: number): Promise<StoredBytes>;
  /** Store one revision. Replaces a revision with the same key. */
  write(stamp: RevisionStamp, bytes: StoredBytes): Promise<void>;
  /** Drop one revision. Resolves even when it was already gone. */
  remove(documentId: string, revision: number): Promise<void>;
  /** How full the backing store is, or `null` when it cannot say. */
  estimate(): Promise<StorageEstimate | null>;
}

// ---------------------------------------------------------------------------
// The autosave policy numbers (P8 — starting points, tuned with use)
// ---------------------------------------------------------------------------

/** Encode after this much idle following a change. */
export const AUTOSAVE_IDLE_MS = 30_000;
/** Encode at least this often while continuously dirty. */
export const AUTOSAVE_CEILING_MS = 120_000;
/** How many autosave revisions retention keeps per document. */
export const RETAINED_AUTOSAVES = 10;
/**
 * The fraction of quota the store aims to stay under.
 *
 * Eviction starts when a write would land above it. Below 1 because quota
 * exhaustion does not fail only this feature: OPFS shares the origin's budget
 * with everything else the app may ever store, and the browser's own estimate
 * is itself approximate.
 */
const QUOTA_HEADROOM = 0.9;

/**
 * The event-driven autosave clock (P8): not a bare timer.
 *
 * Two timers, three rules. A change restarts the 30 s idle timer, so a burst
 * of edits costs one encode after the burst. The first change since the last
 * encode also starts a 2 min ceiling that later changes do *not* restart, so
 * continuous editing still hits storage every two minutes — a bare idle timer
 * would miss the edit before the crash, which is the edit autosave exists for.
 * {@link AutosaveScheduler.noteSettled} stops both.
 *
 * The scheduler decides *when*; whether there is anything worth writing is the
 * caller's (`flush` re-checks whether the model changed since the last encode,
 * so a timer that fires after an explicit save writes nothing).
 *
 * **Nothing here re-arms itself** (`F3a`). Since an autosave no longer marks
 * the document saved, a scheduler that treated "still dirty" as "arm again"
 * would encode a document nobody is editing every two minutes forever; the
 * timers are armed by *changes* only, which is the same rule as before and now
 * load-bearing.
 */
export class AutosaveScheduler {
  #idle: ReturnType<typeof setTimeout> | null = null;
  #ceiling: ReturnType<typeof setTimeout> | null = null;
  readonly #flush: () => void;
  readonly #idleMs: number;
  readonly #ceilingMs: number;

  constructor(flush: () => void, idleMs = AUTOSAVE_IDLE_MS, ceilingMs = AUTOSAVE_CEILING_MS) {
    this.#flush = flush;
    this.#idleMs = idleMs;
    this.#ceilingMs = ceilingMs;
  }

  /** The model changed since the last encode: restart idle, arm the ceiling. */
  noteChange(): void {
    if (this.#idle !== null) clearTimeout(this.#idle);
    this.#idle = setTimeout(() => {
      this.#idle = null;
      this.#flush();
    }, this.#idleMs);
    if (this.#ceiling === null) {
      this.#ceiling = setTimeout(() => {
        this.#ceiling = null;
        this.#flush();
      }, this.#ceilingMs);
    }
  }

  /**
   * Nothing is left to encode — stand down.
   *
   * Named for *that*, not for "clean" (`F3a`): the two stopped being the same
   * question when an autosave stopped marking the document saved. The document
   * is settled after an explicit save, a load, a new document **and** after an
   * autosave encode, and in the last of those it is still dirty — the work is
   * recoverable but the user's file is out of date, which is the dot's business
   * and not this clock's.
   */
  noteSettled(): void {
    if (this.#idle !== null) clearTimeout(this.#idle);
    if (this.#ceiling !== null) clearTimeout(this.#ceiling);
    this.#idle = null;
    this.#ceiling = null;
  }
}

// ---------------------------------------------------------------------------
// Recovery, retention and quota policy — pure over `RevisionInfo`
// ---------------------------------------------------------------------------

/** What boot found worth offering to restore. */
export interface RecoveryCandidate {
  readonly documentId: string;
  /** The newest autosave revision — what "Recover" would load. */
  readonly revision: number;
  readonly name: string;
  readonly savedAt: number;
}

/**
 * The document whose newest work exists only as an autosave, if any (§5).
 *
 * A document qualifies when its newest revision is an autosave — strictly
 * newer than its last explicit save, or belonging to a document that was
 * never explicitly saved at all. Among several qualifying documents the most
 * recently written wins; the others are offered on later boots once this one
 * is recovered or discarded, rather than queued into a dialog nobody asked
 * for.
 */
/**
 * The highest revision number the store already holds for one lineage, or `0`
 * for a lineage it holds nothing of (`F3c`).
 *
 * **What a caller must mint after**, and the reason it is shared rather than
 * written per call site: the store's revision is a per-lineage sequence
 * (`RevisionStamp.revision`), and two writes under one number are the fork
 * `F3a` recorded. Since an opened document keys by its own id, its store may
 * already hold revisions from an earlier session — restarting at 1 would
 * overwrite one of them, and `findRecovery` would then rank the newer work
 * *below* an older explicit save and never offer it.
 *
 * Saves are counted beside autosaves deliberately: the sequence is the
 * lineage's, not each kind's.
 */
export function newestRevision(
  revisions: readonly RevisionInfo[],
  documentId: string,
): number {
  return revisions.reduce(
    (newest, info) => (info.documentId === documentId ? Math.max(newest, info.revision) : newest),
    0,
  );
}

export function findRecovery(revisions: readonly RevisionInfo[]): RecoveryCandidate | null {
  const newestAutosave = new Map<string, RevisionInfo>();
  const newestSave = new Map<string, number>();
  for (const info of revisions) {
    if (info.kind === "autosave") {
      const seen = newestAutosave.get(info.documentId);
      if (seen === undefined || info.revision > seen.revision) {
        newestAutosave.set(info.documentId, info);
      }
    } else {
      const seen = newestSave.get(info.documentId) ?? -1;
      if (info.revision > seen) newestSave.set(info.documentId, info.revision);
    }
  }

  let best: RevisionInfo | null = null;
  for (const [documentId, autosave] of newestAutosave) {
    const saved = newestSave.get(documentId);
    if (saved !== undefined && saved > autosave.revision) continue;
    if (best === null || autosave.savedAt > best.savedAt) best = autosave;
  }
  if (best === null) return null;
  return {
    documentId: best.documentId,
    revision: best.revision,
    name: best.name,
    savedAt: best.savedAt,
  };
}

/**
 * Enforce P8's retention on one document: the newest
 * {@link RETAINED_AUTOSAVES} autosaves and the newest explicit save stay,
 * everything older goes. Called after each successful write, so the store
 * never drifts far from the policy.
 */
export async function pruneRevisions(store: DocumentStore, documentId: string): Promise<void> {
  const mine = (await store.list()).filter((info) => info.documentId === documentId);
  const doomed = [
    ...beyondNewest(mine.filter((info) => info.kind === "autosave"), RETAINED_AUTOSAVES),
    ...beyondNewest(mine.filter((info) => info.kind === "save"), 1),
  ];
  for (const info of doomed) {
    await store.remove(documentId, info.revision);
  }
}

function beyondNewest(revisions: RevisionInfo[], keep: number): RevisionInfo[] {
  return revisions.sort((a, b) => b.revision - a.revision).slice(keep);
}

/**
 * Make room for an incoming write, oldest revision first (P8).
 *
 * Nothing of `spareDocumentId` — the open document — is ever evicted here:
 * retention already caps that lineage at eleven revisions, and evicting the
 * open document's history to store the open document would be the tail eating
 * the dog. Other documents' revisions go oldest-first, explicit saves
 * included; an explicit save mirrors a file the user holds on disk, where an
 * autosave may be the only copy in existence, which is why age rather than
 * kind orders the queue exactly as P8 says.
 *
 * A `null` estimate means the backend cannot say how full it is, and evicting
 * on a guess would delete real revisions to solve a hypothetical problem — so
 * nothing happens, and an actually-full store surfaces as the write's own
 * rejection, kept and retried by the caller.
 */
export async function evictForQuota(
  store: DocumentStore,
  spareDocumentId: string,
  incomingBytes: number,
): Promise<void> {
  const estimate = await store.estimate();
  if (estimate === null || estimate.quota <= 0) return;
  const budget = estimate.quota * QUOTA_HEADROOM;
  let usage = estimate.usage;
  if (usage + incomingBytes <= budget) return;

  const victims = (await store.list())
    .filter((info) => info.documentId !== spareDocumentId)
    .sort((a, b) => a.savedAt - b.savedAt || a.revision - b.revision);
  for (const victim of victims) {
    if (usage + incomingBytes <= budget) return;
    await store.remove(victim.documentId, victim.revision);
    usage -= victim.size;
  }
}

// ---------------------------------------------------------------------------
// Web Locks: one writer per document lineage (§5)
// ---------------------------------------------------------------------------

/**
 * The three answers a lock request can come back with, kept apart because the
 * caller does opposite things: `held` and `unsupported` both allow writing —
 * one guarded, one because there is nothing to guard with — while `busy`
 * means another tab is autosaving this document and this one must not.
 */
export type DocumentLock =
  | { readonly state: "held"; release(): void }
  | { readonly state: "busy" }
  | { readonly state: "unsupported" };

interface LockManagerLike {
  request(
    name: string,
    options: { mode: "exclusive"; ifAvailable: boolean },
    callback: (lock: unknown) => unknown,
  ): Promise<unknown>;
}

/**
 * Try to become `documentId`'s single writer for the life of this tab.
 *
 * The lock is held by parking the callback on a promise that resolves only at
 * `release()`; the browser releases it automatically when the tab dies, which
 * is exactly the lifetime autosave wants. `ifAvailable` rather than waiting:
 * a tab that cannot have the lock should fall back to a fresh document now,
 * not stall boot until the other tab closes.
 */
export function acquireDocumentLock(documentId: string): Promise<DocumentLock> {
  const locks = (globalThis.navigator as unknown as { locks?: LockManagerLike } | undefined)
    ?.locks;
  if (!locks || typeof locks.request !== "function") {
    return Promise.resolve({ state: "unsupported" });
  }
  return new Promise((resolve) => {
    let release: () => void = () => {};
    const held = new Promise<void>((done) => {
      release = done;
    });
    locks
      .request(`aurora-document-${documentId}`, { mode: "exclusive", ifAvailable: true }, (lock) => {
        if (lock === null) {
          resolve({ state: "busy" });
          return undefined;
        }
        resolve({ state: "held", release });
        return held;
      })
      // A rejected request is unexpected (the callback above cannot throw), so
      // fail towards not writing: two writers is the one outcome this exists
      // to rule out.
      .catch(() => resolve({ state: "busy" }));
  });
}

// ---------------------------------------------------------------------------
// The OPFS backend
// ---------------------------------------------------------------------------
//
// Layout, chosen so that everything ordering and retention need is recoverable
// from names alone — there is no index file to fall out of step with reality:
//
//   aurora-documents/<documentId>/r0000000042.autosave   revision bytes
//   aurora-documents/<documentId>/r0000000041.save
//   aurora-documents/<documentId>/name.txt               display name, latest wins
//
// A revision file appears atomically: `createWritable` writes to a swap file
// the backend commits on `close()`, so a crash mid-write leaves the previous
// state rather than half a document. `savedAt` and `size` come from the stored
// `File`'s own metadata rather than being recorded twice.
//
// The API is reached through local minimal interfaces and casts, the same way
// `state.svelte.ts` reaches the file pickers and for the same reason: the
// typings differ across TypeScript versions and the API is not in every
// browser, so the surface used is spelled out here and feature-detected at
// `openDocumentStore`.

interface OpfsWritable {
  write(data: BufferSource): Promise<void>;
  close(): Promise<void>;
}

interface OpfsFileHandle {
  getFile(): Promise<File>;
  createWritable(): Promise<OpfsWritable>;
}

interface OpfsDirectoryHandle {
  getDirectoryHandle(name: string, options?: { create?: boolean }): Promise<OpfsDirectoryHandle>;
  getFileHandle(name: string, options?: { create?: boolean }): Promise<OpfsFileHandle>;
  removeEntry(name: string, options?: { recursive?: boolean }): Promise<void>;
  keys(): AsyncIterableIterator<string>;
}

const BASE_DIR = "aurora-documents";
const NAME_FILE = "name.txt";
const REVISION_PATTERN = /^r(\d+)\.(autosave|save)$/;

function revisionFileName(revision: number, kind: RevisionKind): string {
  // Padded so a directory listing reads in order; parsing sorts numerically,
  // so a revision past ten digits merely loses the cosmetic alignment.
  return `r${String(revision).padStart(10, "0")}.${kind}`;
}

/**
 * Open the origin-private file system as a {@link DocumentStore}, or report
 * that this browser cannot provide one.
 *
 * `null` — not a throw — when the API is missing or incomplete, because a
 * browser without OPFS is a supported environment in which autosave simply
 * does not run. The `createWritable` probe matters: Safari ships OPFS but
 * main-thread writes need it, and pretending to have a store that rejects
 * every write would turn a capability gap into a stream of errors.
 */
export async function openDocumentStore(): Promise<DocumentStore | null> {
  const storage = (
    globalThis.navigator as unknown as
      | {
          storage?: {
            getDirectory?: () => Promise<OpfsDirectoryHandle>;
            estimate?: () => Promise<{ usage?: number; quota?: number }>;
          };
        }
      | undefined
  )?.storage;
  if (!storage || typeof storage.getDirectory !== "function") return null;

  const globals = globalThis as unknown as {
    FileSystemFileHandle?: { prototype: { createWritable?: unknown } };
    FileSystemDirectoryHandle?: { prototype: { keys?: unknown } };
  };
  if (typeof globals.FileSystemFileHandle?.prototype.createWritable !== "function") return null;
  if (typeof globals.FileSystemDirectoryHandle?.prototype.keys !== "function") return null;

  try {
    const root = await storage.getDirectory.call(storage);
    const base = await root.getDirectoryHandle(BASE_DIR, { create: true });
    const estimate =
      typeof storage.estimate === "function" ? storage.estimate.bind(storage) : null;
    return new OpfsDocumentStore(base, estimate);
  } catch (error) {
    console.warn("Aurora: browser storage is unavailable; autosave is off", error);
    return null;
  }
}

class OpfsDocumentStore implements DocumentStore {
  readonly #base: OpfsDirectoryHandle;
  readonly #estimate: (() => Promise<{ usage?: number; quota?: number }>) | null;

  constructor(
    base: OpfsDirectoryHandle,
    estimate: (() => Promise<{ usage?: number; quota?: number }>) | null,
  ) {
    this.#base = base;
    this.#estimate = estimate;
  }

  async list(): Promise<RevisionInfo[]> {
    const out: RevisionInfo[] = [];
    for await (const documentId of this.#base.keys()) {
      let dir: OpfsDirectoryHandle;
      try {
        dir = await this.#base.getDirectoryHandle(documentId);
      } catch {
        // A stray file at the top level is not a document.
        continue;
      }
      const name = await readName(dir);
      for (const entry of await revisionEntries(dir)) {
        try {
          const file = await (await dir.getFileHandle(entry.fileName)).getFile();
          out.push({
            documentId,
            revision: entry.revision,
            kind: entry.kind,
            name,
            savedAt: file.lastModified,
            size: file.size,
          });
        } catch {
          // Removed underneath us — another tab's retention, or the browser
          // reclaiming space. Listing what remains is the job.
        }
      }
    }
    return out;
  }

  async read(documentId: string, revision: number): Promise<StoredBytes> {
    const dir = await this.#base.getDirectoryHandle(documentId);
    const entry = (await revisionEntries(dir)).find((it) => it.revision === revision);
    if (entry === undefined) {
      throw new Error(`no stored revision ${revision} of document ${documentId}`);
    }
    const file = await (await dir.getFileHandle(entry.fileName)).getFile();
    return new Uint8Array(await file.arrayBuffer());
  }

  async write(stamp: RevisionStamp, bytes: StoredBytes): Promise<void> {
    const dir = await this.#base.getDirectoryHandle(stamp.documentId, { create: true });
    // Bytes first, name second: the revision is the record and the name is
    // display, so a crash between the two costs a label, not a document.
    const handle = await dir.getFileHandle(revisionFileName(stamp.revision, stamp.kind), {
      create: true,
    });
    const stream = await handle.createWritable();
    try {
      await stream.write(bytes);
    } finally {
      await stream.close();
    }
    try {
      const nameHandle = await dir.getFileHandle(NAME_FILE, { create: true });
      const nameStream = await nameHandle.createWritable();
      try {
        await nameStream.write(new TextEncoder().encode(stamp.name));
      } finally {
        await nameStream.close();
      }
    } catch (error) {
      console.warn("Aurora: could not record the document's name in storage", error);
    }
  }

  async remove(documentId: string, revision: number): Promise<void> {
    let dir: OpfsDirectoryHandle;
    try {
      dir = await this.#base.getDirectoryHandle(documentId);
    } catch {
      return; // Already gone, which is what remove was for.
    }
    const entries = await revisionEntries(dir);
    const entry = entries.find((it) => it.revision === revision);
    if (entry !== undefined) {
      try {
        await dir.removeEntry(entry.fileName);
      } catch {
        return;
      }
    }
    if (entries.length <= (entry === undefined ? 0 : 1)) {
      // The last revision is gone; take the name file and the directory with
      // it, so a discarded document does not haunt every future `list`.
      try {
        await this.#base.removeEntry(documentId, { recursive: true });
      } catch {
        // Another tab may have raced a write into it; leaving it is fine.
      }
    }
  }

  async estimate(): Promise<StorageEstimate | null> {
    if (this.#estimate === null) return null;
    try {
      const raw = await this.#estimate();
      return { usage: raw.usage ?? 0, quota: raw.quota ?? 0 };
    } catch {
      return null;
    }
  }
}

interface RevisionEntry {
  readonly revision: number;
  readonly kind: RevisionKind;
  readonly fileName: string;
}

async function revisionEntries(dir: OpfsDirectoryHandle): Promise<RevisionEntry[]> {
  const out: RevisionEntry[] = [];
  for await (const fileName of dir.keys()) {
    const match = REVISION_PATTERN.exec(fileName);
    if (match === null) continue;
    out.push({
      revision: Number.parseInt(match[1], 10),
      kind: match[2] as RevisionKind,
      fileName,
    });
  }
  return out;
}

async function readName(dir: OpfsDirectoryHandle): Promise<string> {
  try {
    const file = await (await dir.getFileHandle(NAME_FILE)).getFile();
    return (await file.text()).trim();
  } catch {
    return "";
  }
}
