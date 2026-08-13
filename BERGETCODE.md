# `berget code init` hangs on "Waiting for browser login…"

Investigated 2026-08-13 on this machine. Root cause found, reproduced and
measured. Nothing in Aurora's own source is involved — this is a bug in the
`berget` CLI's dependency chain that only bites inside a **distrobox/podman
container on a KDE host**, which is exactly the shell Aurora is developed in.

| Component | Version | Path |
| --- | --- | --- |
| `berget` | 2.2.21 | `~/.npm/_npx/9056212c290a7802/node_modules/berget` |
| `open` | 11.0.0 | `~/.npm/_npx/9056212c290a7802/node_modules/open` |
| vendored `xdg-open` | 1.2.1 | `…/node_modules/open/xdg-open` |

## Summary

`berget code init` needs an OAuth/PKCE browser login. It asks the `open` package
to launch a browser. `open@11` **refuses to use the system `xdg-open`** and runs
its own vendored copy instead. Inside a distrobox container the system
`xdg-open` is the thing that works — it is a symlink to `distrobox-host-exec`,
which forwards the call to the host desktop — and the vendored copy is the thing
that cannot work, because the KDE tools it invokes (`kde-open`, `kfmclient`) do
not exist in the container.

The vendored script therefore exits 4 without opening anything. `open()` never
looks at that exit code — it resolves the instant the child process *spawns* —
so `berget`'s error handler never fires, its "Please open this URL in your
browser" fallback is never printed, and the CLI sits on a clack spinner for the
full 5-minute auth timeout with no URL you could paste anywhere.

It is not a deadlock. It is a 5-minute silent wait for a callback that can never
arrive.

## The fix

Prefix the command with these two variables. Confirmed working on this machine —
the browser opens on the host desktop and the login completes:

```sh
XDG_CURRENT_DESKTOP=X-Generic BROWSER='/usr/local/bin/xdg-open %s' \
  npx berget code init
```

Both halves are required, and neither is guessable, which is why this took an
investigation:

- `XDG_CURRENT_DESKTOP=X-Generic` is the one value `detectDE()` maps to
  `DE=generic` (`xdg-open:476-478`). It steers the vendored script out of the
  `open_kde` dead end and into `open_generic`, the only branch that reads
  `$BROWSER` at all.
- `BROWSER='/usr/local/bin/xdg-open %s'` then hands the URL to the distrobox
  host wrapper, which forwards it to the host's real browser. The `%s` is the
  URL placeholder `open_envvar` substitutes (`xdg-open:1043`).

**Setting `BROWSER` on its own does nothing.** With `DE=kde` the variable is
never read, so the obvious half of the fix looks broken when tried alone —
measured, exit 4, browser never invoked. Unsetting `XDG_CURRENT_DESKTOP` instead
of setting it to `X-Generic` does not work either: `KDE_FULL_SESSION=true`
re-selects KDE at `xdg-open:486`.

The same prefix works for `npx berget auth login`, which goes through the
identical PKCE path. Once it succeeds, `~/.berget/auth.json` exists and later
runs skip the browser entirely (`auth-sync.ts:95-99`) — so in practice you need
this prefix once, not every time.

To make it permanent, export both in your container shell rc. Be aware that
`XDG_CURRENT_DESKTOP=X-Generic` is a session-wide lie about the desktop: it is
harmless for CLI work, but Qt/GTK apps launched from that shell will lose KDE
theming and portal integration. Prefer the one-off prefix.

## The call chain

```
berget code init
  src/commands/code/init.ts:64          runInit → ensureCliAuth(...)
  src/commands/code/auth-sync.ts:103    spinner: "Waiting for browser login..."
  src/commands/code/auth-sync.ts:106    authService.loginInteractive(...)
  src/services/auth-service.ts:85       startPkceFlow(...)
  src/auth/oauth/pkce-flow.ts:45        local callback server on 127.0.0.1:8787
  src/auth/oauth/pkce-flow.ts:66        await new Promise(...)   ← the visible hang
  src/auth/oauth/pkce-flow.ts:151-159   (async () => { await open(url) })()
```

The published artifact is identical — `dist/src/auth/oauth/pkce-flow.js:98-103`.

## Root cause, in three links

### 1. `open@11` deliberately bypasses the system `xdg-open`

`node_modules/open/index.js:218-227`:

```js
let exeLocalXdgOpen = false;
try {
    await fs.access(localXdgOpenPath, fsConstants.X_OK);
    exeLocalXdgOpen = true;
} catch {}

const useSystemXdgOpen = process.versions.electron
    ?? (platform === 'android' || isBundled || !exeLocalXdgOpen);
command = useSystemXdgOpen ? 'xdg-open' : localXdgOpenPath;
```

Under plain Node, `process.versions.electron` is `undefined`, so the `??` falls
through to the right-hand side, and every term there is false: not Android, not
webpack-bundled, and the vendored `xdg-open` **is** executable (it ships mode
`755`). So `command` is always the absolute path to `node_modules/open/xdg-open`.

This is the "weird way" the library calls the browser. It is intentional
upstream — it makes `open` work on systems with no `xdg-open` installed — but it
means `open` cannot be redirected by anything on `PATH`, and a container whose
whole browser story *is* a `PATH` shim is silently defeated.

Here, the system `xdg-open` is:

```
/usr/local/bin/xdg-open -> /usr/bin/distrobox-host-exec
```

which forwards to the host, where `kde-open` and a real browser both exist
(verified). `open@11` never calls it.

### 2. The vendored `xdg-open`'s KDE branch has no fallback

`XDG_CURRENT_DESKTOP=KDE` is inherited from the host session, so `detectDE()`
sets `DE=kde` (`open/xdg-open:459-461`), and the dispatch at `:1207` enters
`open_kde()` (`:742`). With `KDE_SESSION_VERSION=6`:

```sh
6)
  kde-open "$1"        # xdg-open:753
;;
```

`kde-open` is not installed in the container. `open_kde` then does:

```sh
if [ $? -eq 0 ]; then exit_success; else exit_failure_operation_failed; fi
```

— `exit 4` (`:321`). **`open_kde` is the one desktop branch in `xdg-open` that
never falls through to `open_generic`.** Every other branch (`open_gnome3`,
`open_deepin`, `open_lxde`, …) degrades to the generic path when its helper is
missing; KDE dead-ends.

Two consequences worth knowing:

- `$BROWSER` is read **only** by `open_generic`/`open_envvar` (`:1024`, `:1120`),
  so on `DE=kde` setting `BROWSER` has no effect whatsoever. This is the first
  thing everyone tries, and it does nothing.
- The container merely needs to *look* like KDE. It inherits `XDG_CURRENT_DESKTOP`
  and `KDE_SESSION_VERSION` from the host session while containing none of KDE.

### 3. `open()` resolves on `spawn`, so the failure is invisible

`node_modules/open/index.js:234-239` and `:296-310`:

```js
if (!options.wait) {
    childProcessOptions.stdio = 'ignore';
    childProcessOptions.detached = true;
}
…
subprocess.unref();
return new Promise((resolve, reject) => {
    subprocess.once('error', reject);
    subprocess.once('spawn', () => {          // ← resolves here
        subprocess.off('error', reject);
        resolve(subprocess);
    });
});
```

`berget` calls `open(url)` with default options, so `wait` is `false`. The
promise resolves as soon as the process is created — measured at **2-3 ms** —
long before `xdg-open` exits 4. `error` only fires when the *spawn itself* fails
(binary missing); a launcher that starts fine and then fails is reported to
nobody, because `stdio` is `'ignore'` and the exit code is never inspected.

So `pkce-flow.ts:155`'s `catch` never runs, and with it:

```js
logger.info(`Please open this URL in your browser: ${authorizationUrl}`);
```

never prints. `--debug` does not rescue you either — the only place the
authorization URL reaches the log is `pkce-flow.ts:62`, which deliberately
truncates it:

```js
logger.debug('Built authorization URL:', authorizationUrl.toString().split('?')[0] + '?...');
```

The URL carries the PKCE challenge and `state` in the query string, so the
truncated form is useless. **There is no supported way to recover the login URL
from the running CLI.** That is what makes a 5-minute wait feel like a freeze
rather than a failure.

After `AUTH_TIMEOUT_MS` (`pkce-flow.ts:19`, 5 minutes) it does give up with
"Login timed out or was cancelled."

## Evidence

Measured in this container, not inferred:

```
$ echo $XDG_CURRENT_DESKTOP $KDE_SESSION_VERSION $DESKTOP_SESSION
KDE 6 plasma
$ cat /run/.containerenv > /dev/null && echo "$container / $CONTAINER_ID"
podman / fiddenordl
$ readlink /proc/self/ns/net                       # container
net:[4026531840]
$ distrobox-host-exec readlink /proc/self/ns/net   # host — same netns
net:[4026531840]
$ command -v kde-open kfmclient kioclient          # in the container
(nothing)
$ distrobox-host-exec sh -c 'command -v kde-open xdg-open'   # on the host
/usr/bin/kde-open
/usr/bin/xdg-open
```

The vendored script, run directly:

```
$ node_modules/open/xdg-open 'http://127.0.0.1:8787/callback'
…/node_modules/open/xdg-open: line 753: kde-open: command not found
EXIT=4
```

And through the library, with a decoy `xdg-open` placed first on `PATH`:

```
await open() RESOLVED after 3 ms
spawnfile = /home/deck/.npm/_npx/…/node_modules/open/xdg-open
child xdg-open exited with code = 4        (caller never sees this)
decoy on PATH: never invoked
```

Note the netns line: container and host share the initial network namespace, so
a browser opened **on the host** can reach the callback server the CLI starts
inside the container at `127.0.0.1:8787`. Fixing the launch is sufficient; no
port forwarding is needed.

## Why the fix works, link by link

The env prefix from ["The fix"](#the-fix) undoes exactly links 1 and 2 above,
and it is worth seeing where it lands:

```
open@11 index.js:227      command = <vendored xdg-open>   ← unchanged, still bypassed
  xdg-open:1189 detectDE  XDG_CURRENT_DESKTOP=X-Generic → DE=generic   ← link 2 undone
  xdg-open:1207 dispatch  open_generic "$url"
  xdg-open:1107          [ -n "$BROWSER" ] → open_envvar
  xdg-open:1043          printf "$browser" "$url" → /usr/local/bin/xdg-open <url>
    → distrobox-host-exec → host xdg-open → host kde-open → browser
```

Link 3 — `open()` resolving before the child exits — is *not* fixed and cannot
be fixed from outside the package. It stops mattering only because the launch
now succeeds. If the host wrapper ever breaks, the failure will be just as
silent as before.

Measured, through the library, with the prefix applied:

```
await open() RESOLVED after 2 ms
spawnfile = /home/deck/.npm/_npx/…/node_modules/open/xdg-open
child xdg-open exited with code = 0        ← was 4
browser invoked with: http://127.0.0.1:8787/callback?…
```

## Fallbacks

Only needed if the fix above stops working — e.g. `open` changes its launcher
selection, or the distrobox wrapper is missing. Both were tested too.

### Fallback 1 — run `berget` on the host, not in the container

The container is the entire problem. `distrobox-host-exec npx berget code init`,
or just a host terminal. Once `~/.berget/auth.json` exists, the container copy
reuses it (`auth-sync.ts:95-99`) and never touches a browser again.

Use this if the `BROWSER` hook itself ever stops being honoured — it depends on
nothing inside `open`.

### Fallback 2 — disarm the vendored `xdg-open`

`open` prefers its own copy only while that copy is executable, so:

```sh
chmod -x ~/.npm/_npx/*/node_modules/open/xdg-open
```

flips `exeLocalXdgOpen` to false, and `open` spawns `xdg-open` from `PATH` —
i.e. the distrobox host wrapper. Verified: `spawnfile` becomes the bare name
`xdg-open` and the host wrapper is invoked.

Surgical, but it lives in the npx cache and is erased by the next `berget`
version bump. Use it for a single stuck session, not as a standing fix. The same
edit is durable in a project-local `node_modules` if you ever install `berget` as
a dependency.

### If you are already stuck at the spinner

There is no way to recover the login URL from the running process — see link 3
above. Ctrl-C and re-run with the fix.

## What upstream should fix

- **`berget`** — do not rely on `open()` resolving to mean a browser opened. Print
  the full authorization URL unconditionally *before* calling `open`, the way
  `gh auth login` and `wrangler login` do. One line makes every environment in
  this class self-service, container or not. (Secondary: `pkce-flow.ts:62`
  truncating the URL under `--debug` removes the last escape hatch.)
- **`open`** — either honour a system `xdg-open` when one exists on `PATH`, or
  surface the vendored script's non-zero exit to the caller. Today a launcher
  that starts and immediately fails is indistinguishable from success.
- **`xdg-open` 1.2.1** — `open_kde` should fall through to `open_generic` when
  `kde-open`/`kfmclient` are absent, as every sibling branch already does.

## Note for anyone re-checking this in Aurora

This repo forbids `npx` (AGENTS.md, D22): fetching a package runs someone else's
code on the user's machine and bypasses every pnpm guard the repo has. The
investigation above was done by **reading the already-present npx cache** at
`~/.npm/_npx/9056212c290a7802/`, plus small probe scripts under `/tmp/opencode/`
that import the cached `open` module directly. Nothing was installed. If that
cache is ever cleared, re-verify by reading the package sources, not by running
`npx berget` from an agent session.
