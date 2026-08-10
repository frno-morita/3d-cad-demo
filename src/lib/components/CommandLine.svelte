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
  // Deliberately absent, and each is on the Phase 1 checklist as its own item:
  // the autocomplete dropdown, ArrowUp line history, and clickable option
  // chips. The keyword row below is *text*, not buttons, for that reason.
  // Focus-on-type left that list at `2.7`: the shell drives it through
  // `focusInput` below.

  import { aurora } from "$lib/aurora/state.svelte";
  import { Input } from "$lib/components/ui/input";

  let text = $state("");
  let inputRef = $state<HTMLInputElement | null>(null);

  const prompt = $derived(aurora.prompt);

  // The core leaves `message` empty when idle precisely so the label is the
  // chrome's to choose; a running command's prompt text replaces it.
  const label = $derived(prompt.message === "" ? "Command" : prompt.message);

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

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter") {
      // An empty submission is meaningful — it is Enter — so this does not
      // return early on a blank line.
      event.preventDefault();
      aurora.commandInput(text);
      text = "";
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      aurora.cancelCommand();
      text = "";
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
    {label}
  </label>

  <Input
    id="command-line-input"
    bind:ref={inputRef}
    bind:value={text}
    {onkeydown}
    disabled={!aurora.ready}
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    placeholder="Type a command"
    class="h-6 max-w-96 font-mono text-xs"
  />

  {#if prompt.command}
    <span class="text-muted-foreground shrink-0 font-mono">{prompt.command}</span>
  {/if}

  {#if prompt.keywords.length > 0}
    <!--
      Text, not chips. Clickable options are a separate checklist item; showing
      what the prompt accepts is what makes the prompt usable at all.
    -->
    <span class="text-muted-foreground shrink-0 font-mono">
      {#each prompt.keywords as keyword, index (keyword)}{index > 0
          ? " "
          : ""}<span class:underline={keyword === prompt.defaultKeyword}>{keyword}</span>{/each}
    </span>
  {/if}

  <div class="min-w-0 flex-1"></div>

  {#if prompt.error}
    <!--
      The failure text is the core's, not a restatement of it: an ambiguous
      command already names its candidates in this string, which is why
      `prompt.candidates` is not rendered beside it.
    -->
    <span class="text-destructive truncate">{prompt.error}</span>
  {/if}
</div>
