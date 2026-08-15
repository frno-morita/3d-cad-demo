<script lang="ts">
  // Phase 1's chrome: the line the user types commands into.
  //
  // Thin by construction (invariant 6). Every rule about what an input means —
  // what resolves a command name, when Enter repeats the last one, which
  // keywords a prompt accepts, what a rejection says — lives in Rust, in
  // `crate/src/command/`, where ~110 host tests cover it. This file submits
  // strings and renders what comes back.
  //
  // **It pulls.** Rust has no channel into JS (D1), so there is no subscription
  // here: `aurora.commandInput` assigns `aurora.prompt` from what the core
  // returned, and the markup is `$derived` off that.
  //
  // `1.11` added the three affordances `1.3` left out — ArrowUp history, the
  // completion dropdown and clickable keyword chips — plus the unit `1.7` left
  // unnamed on the line that reads it (`promptUnit` below), and every one of
  // them is built over the `PromptState` mirror this component already
  // receives, with no new Rust and no `state.svelte.ts` edit. The load-bearing
  // part of that:
  // **none of them resolves anything.** A chip and a completion *submit the
  // keyword's full text* through the same `aurora.commandInput` Enter uses, so
  // prefix matching, abbreviation and ambiguity stay in
  // `crate/src/command/registry.rs` where they are tested. The prefix filter
  // below chooses what to *show*; it never decides what an input means.
  //
  // Focus-on-type is `2.7`'s: the shell drives it through `focusInput` below.

  import { tick } from "svelte";

  import { aurora, PromptMode } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";
  import { Input } from "$lib/components/ui/input";

  /**
   * Extra completion candidates for the **idle** prompt — command names.
   *
   * Live since `TOOL-205`, and deliberately a prop rather than a list built
   * here (D12). A running prompt already ships its keywords in `PromptState`,
   * so the dropdown works mid-command with no boundary change; the command
   * names cross from Rust at startup via `state.svelte.ts`'s `commandNames`,
   * read once on `attach` because registrations are startup-only. The shell
   * passes it in and nothing in this component resolves it — the filter
   * below chooses what to *show*; what an input *means* stays in Rust.
   */
  let { commandNames = [] }: { commandNames?: string[] } = $props();

  let text = $state("");
  let inputRef = $state<HTMLInputElement | null>(null);
  let listRef = $state<HTMLDivElement | null>(null);

  const prompt = $derived(aurora.prompt);

  // The core leaves `message` empty when idle precisely so the label is the
  // chrome's to choose; a running command's prompt text replaces it.
  const label = $derived(prompt.message === "" ? "Command" : prompt.message);

  /**
   * The unit a bare number typed *now* would be read in, or `""` when nothing
   * is asking for a length.
   *
   * Folded in from `1.7`'s session, which recorded the requirement in this
   * row's brief rather than opening a row over one string in this file. Since
   * `1.7` a bare `3500` at a length prompt is 3500 *display units*, and the
   * only place on screen that named the document's unit was `ObjectPanel`'s
   * dev cards — so the line the number is typed into never mentioned the unit
   * that number is read in, and the mistake is silent in both directions
   * (`3.5` under millimetres is 3.5 mm, a plausible nothing).
   *
   * Shown only at a **length** prompt, which is exactly `AwaitingPoint` and
   * `AwaitingNumber`: `1.7` settled `Expect::Number` as a length prompt, and
   * the idle line takes no measurement, so a permanent badge there would be
   * furniture. `aurora.displayUnit` is re-read after every submission by
   * `state.svelte.ts`'s own model-change path, `Units` included, so this
   * cannot lag the thing it names.
   */
  const promptUnit = $derived(
    prompt.mode === PromptMode.AwaitingPoint || prompt.mode === PromptMode.AwaitingNumber
      ? aurora.displayUnit
      : "",
  );

  // Whether the session is between commands, read from the prompt the core
  // hands back rather than from a flag kept here — the same rule `Toolbar`
  // follows, for the same reason: a click, an undo and a viewport pick all
  // move the session.
  const idle = $derived(prompt.mode === PromptMode.Idle);

  // ---------------------------------------------------------------------
  // Completion
  //
  // Candidates come from the prompt when one offers keywords, and from
  // `commandNames` otherwise, so the two sources never merge into a list where
  // a keyword and a command name mean different things at the same caret.
  // ---------------------------------------------------------------------

  const candidates = $derived(prompt.keywords.length > 0 ? prompt.keywords : commandNames);

  /** Which row of `matches` the keyboard has selected; `-1` is "the typed text". */
  let completionIndex = $state(-1);

  /**
   * Candidates the typed text is a prefix of, case-insensitively.
   *
   * A fully typed candidate closes the list: once the input *is* `Close`, a
   * one-row dropdown saying `Close` is noise over the input it duplicates. It
   * stays open while the prefix still matches several, which is exactly when
   * it is worth reading.
   */
  const matches = $derived.by(() => {
    const typed = text.trim().toLowerCase();
    if (typed === "") return [];
    const hits = candidates.filter((candidate) => candidate.toLowerCase().startsWith(typed));
    return hits.length === 1 && hits[0].toLowerCase() === typed ? [] : hits;
  });

  // Clamped on read rather than reset by an effect: `matches` shrinks on every
  // keystroke, and an index left pointing past its end would submit whatever
  // slid into that row.
  const active = $derived(
    completionIndex >= 0 && completionIndex < matches.length ? completionIndex : -1,
  );

  // Keep the selected row visible. Keyword lists are three or four long, but
  // the command-name list this dropdown is built to take (see `commandNames`)
  // is dozens, and a selection that walks out of view reads as a dead key.
  $effect(() => {
    if (active < 0) return;
    listRef?.children[active]?.scrollIntoView({ block: "nearest" });
  });

  // ---------------------------------------------------------------------
  // History
  //
  // Rhino's recall: ArrowUp at the command prompt walks back through what this
  // session submitted. **Idle only, and only idle submissions are recorded** —
  // mid-command input is answers (a point, a distance, a keyword), and
  // recalling `10` into an idle prompt offers the user a parse error. It is a
  // session convenience and not a log: nothing is persisted, and reopening the
  // document starts empty.
  // ---------------------------------------------------------------------

  /** Oldest first. Capped because a recall list is walked, not searched. */
  const HISTORY_LIMIT = 100;

  let history = $state<string[]>([]);
  /** Position in `history` while recalling; `-1` is "not recalling". */
  let historyIndex = $state(-1);
  /** What was typed before the recall started, restored on the way back down. */
  let draft = "";

  function remember(input: string): void {
    if (input === "") return;
    if (history[history.length - 1] === input) return;
    history.push(input);
    if (history.length > HISTORY_LIMIT) history.shift();
  }

  /** Caret to the end of a recalled line, after Svelte has written the value. */
  async function caretToEnd(): Promise<void> {
    await tick();
    inputRef?.setSelectionRange(text.length, text.length);
  }

  /** ArrowUp. False when there is nothing to recall, so the key stays the browser's. */
  function recallOlder(): boolean {
    if (!idle || history.length === 0) return false;
    if (historyIndex === -1) {
      draft = text;
      historyIndex = history.length;
    }
    if (historyIndex === 0) return true; // already at the oldest; stay there
    historyIndex -= 1;
    text = history[historyIndex];
    void caretToEnd();
    return true;
  }

  /** ArrowDown. Walks forward, and past the newest lands back on the draft. */
  function recallNewer(): boolean {
    if (historyIndex === -1) return false;
    historyIndex += 1;
    if (historyIndex >= history.length) {
      historyIndex = -1;
      text = draft;
      draft = "";
    } else {
      text = history[historyIndex];
    }
    void caretToEnd();
    return true;
  }

  // ---------------------------------------------------------------------
  // Submission
  // ---------------------------------------------------------------------

  /**
   * Submit one line, exactly as given, and reset everything transient.
   *
   * The one path out of this component. A chip, a completion and Enter all
   * come through here so they cannot come to differ — and so the history sees
   * every idle submission however it was made.
   */
  function submit(input: string): void {
    const wasIdle = idle;
    aurora.commandInput(input);
    if (wasIdle) remember(input);
    resetLine();
    // A click on a chip or a completion row took the focus; the next thing the
    // user does is type the answer to the question that click just raised.
    focusInput();
  }

  /** Empty the line and end both browsers with it. */
  function resetLine(): void {
    text = "";
    completionIndex = -1;
    historyIndex = -1;
    draft = "";
  }

  /**
   * Put the caret in the input (`2.7`, focus-on-type — the shell's half of
   * the contract this file's header points at).
   *
   * Called on a printable keydown when no text field has focus, and the key
   * lands here because nothing calls `preventDefault` on that path: the
   * browser's default action — inserting the character into the element
   * focused *at insertion time* — is the delivery mechanism, so this function
   * only has to move the focus first.
   */
  export function focusInput(): void {
    inputRef?.focus();
  }

  // Typing detaches both browsers: the completion selection, because the list
  // it indexed has just changed under it, and the history walk, because an
  // edited recall is a new line — the next ArrowUp starts again from the
  // newest rather than from wherever the walk had reached.
  function oninput() {
    completionIndex = -1;
    historyIndex = -1;
    draft = "";
  }

  /**
   * Whether ArrowUp/ArrowDown steer the completion list rather than history.
   *
   * **An open list wins — unless a recall is already walking.** Both browsers
   * answer to the same two keys, and the list on screen is normally the thing
   * the user is aiming at. The exception is what keeps the two composable once
   * `commandNames` is non-empty and an idle prompt can offer both: a recalled
   * line is *itself* a prefix of the command it names, so it opens a list, and
   * without this the second ArrowUp would steer that list instead of reaching
   * the entry before it. Typing anything detaches the walk (`oninput`), and
   * the list takes the keys back.
   */
  function steersList(): boolean {
    return historyIndex === -1 && matches.length > 0;
  }

  function onkeydown(event: KeyboardEvent) {
    // A key mid-IME-composition is text entry whatever its `key` says — the
    // same first test the shell's global handler makes.
    if (event.isComposing) return;

    if (event.key === "Enter") {
      // An empty submission is meaningful — it is Enter — so this does not
      // return early on a blank line. A selected completion is what Enter
      // submits when there is one: the row is highlighted, and submitting the
      // text under the caret instead would ignore the thing the user aimed at.
      event.preventDefault();
      submit(active >= 0 ? matches[active] : text);
      return;
    }

    if (event.key === "Tab" && !event.shiftKey) {
      // Tab completes, and only while the list is open — otherwise it stays
      // the browser's focus key, and Shift+Tab always is: the way out of a
      // text field backwards has no substitute here. With no row selected it
      // takes the first, which is the only candidate ordering there is (the
      // core's declaration order, preserved through the filter).
      if (matches.length === 0) return;
      event.preventDefault();
      submit(matches[active >= 0 ? active : 0]);
      return;
    }

    if (event.key === "ArrowDown") {
      if (steersList()) {
        event.preventDefault();
        completionIndex = active + 1 >= matches.length ? -1 : active + 1;
        return;
      }
      if (recallNewer()) event.preventDefault();
      return;
    }

    if (event.key === "ArrowUp") {
      if (steersList()) {
        event.preventDefault();
        completionIndex = active - 1 < -1 ? matches.length - 1 : active - 1;
        return;
      }
      if (recallOlder()) event.preventDefault();
      return;
    }

    if (event.key === "Escape") {
      // Unchanged by `1.11`, deliberately: Escape clears the line, and an
      // empty line has no matches, so the list closes as a consequence rather
      // than by a second meaning bolted onto the key. Chords and their order
      // are the shell's (`2.7`).
      event.preventDefault();
      aurora.cancelCommand();
      resetLine();
    }
  }
</script>

<!--
  Docked top, which is Rhino's convention and not an arbitrary choice: the
  command line is read while typing, and the eye is already at the top of the
  window for the toolbar.
-->
<div
  class="bg-card flex h-9 shrink-0 items-center gap-2 border-b px-3 text-xs"
  data-slot="command-line"
>
  <label for="command-line-input" class="text-muted-foreground shrink-0 font-medium">
    {label}{promptUnit === "" ? "" : ` (${promptUnit})`}
  </label>

  <!--
    The input's own box, so the dropdown can hang off it: `absolute` needs a
    positioned ancestor, and anchoring to the shell instead would put the
    list's left edge in a constant that the label's width silently invalidates.
    It carries the width the input used to carry, so the row lays out as before.
  -->
  <div class="relative h-6 w-96 min-w-0 shrink">
    <Input
      id="command-line-input"
      bind:ref={inputRef}
      bind:value={text}
      {onkeydown}
      {oninput}
      disabled={!aurora.ready}
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
      placeholder="Type a command"
      class="h-6 font-mono text-xs"
    />

    {#if matches.length > 0}
      <!--
        Below the input and over everything else: the viewport is a canvas the
        renderer owns, so the list must not be laid out in the flow above it.
      -->
      <div
        bind:this={listRef}
        class="bg-popover text-popover-foreground absolute top-full left-0 z-50 mt-1 max-h-56 w-full overflow-y-auto rounded-lg border p-1 shadow-md"
        data-slot="command-completions"
      >
        {#each matches as match, index (match)}
          <Button
            variant="ghost"
            size="xs"
            class={[
              "w-full justify-start font-mono",
              index === active && "bg-muted text-foreground",
            ]}
            tabindex={-1}
            title={`Submit ${match}`}
            onclick={() => submit(match)}
          >
            {match}
          </Button>
        {/each}
      </div>
    {/if}
  </div>

  {#if prompt.command}
    <span class="text-muted-foreground shrink-0 font-mono">{prompt.command}</span>
  {/if}

  {#if prompt.keywords.length > 0}
    <!--
      Chips, since `1.11`: the keyword row used to be text the user had to
      retype, which is half of what made a mid-command prompt undiscoverable.
      Each button submits its own full text — the same string typing it would
      produce, resolved in the same place — and the default keyword keeps its
      underline, because Enter alone still answers with it.
    -->
    <div class="flex shrink-0 items-center gap-1">
      {#each prompt.keywords as keyword (keyword)}
        <Button
          variant="outline"
          size="xs"
          class={["font-mono", keyword === prompt.defaultKeyword && "underline"]}
          disabled={!aurora.ready}
          title={keyword === prompt.defaultKeyword
            ? `Answer with ${keyword} — what Enter alone submits`
            : `Answer with ${keyword}`}
          onclick={() => submit(keyword)}
        >
          {keyword}
        </Button>
      {/each}
    </div>
  {/if}

  <div class="min-w-0 flex-1"></div>

  {#if prompt.error}
    <!--
      The failure text is the core's, not a restatement of it: an ambiguous
      command already names its candidates in this string, which is why
      `prompt.candidates` is not rendered beside it. The completion list above
      is the general answer to the same need and reads from the prompt's
      keywords, so an ambiguity is still reported once, by the core.
    -->
    <span class="text-destructive truncate">{prompt.error}</span>
  {/if}
</div>
