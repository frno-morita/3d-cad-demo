<script lang="ts">
  import History from "@lucide/svelte/icons/history";

  import { aurora, type RecoveryOffer } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";
  import * as Card from "$lib/components/ui/card";

  // The one question boot can ask (`F3`, PERSISTENCE.md §5): the store holds
  // work newer than the last explicit save — an autosave from a tab that
  // closed without saving — and only the user knows whether it is wanted.
  //
  // Rendered as a blocking overlay rather than a corner toast because the app
  // is genuinely waiting: `#openOnBoot` holds the boot sequence on this
  // answer, and no document exists behind it yet — recovering *is* choosing
  // which document to open. Both answers are explicit; there is no dismiss
  // that leaves the question pending forever.
  //
  // The wording says what each button costs. "Discard" deletes the autosaved
  // revisions (the last explicit save, if any, stays), so it is labelled by
  // that consequence and not as a friendly-sounding "Skip".

  const { offer }: { offer: RecoveryOffer } = $props();

  // The time formatting is presentation and locale is the user's business;
  // 0 means the storage backend lost the timestamp, and a made-up date is
  // worse than none.
  const savedAt = $derived(offer.savedAt > 0 ? new Date(offer.savedAt).toLocaleString() : null);
</script>

<div class="bg-background/80 absolute inset-0 z-50 flex items-center justify-center p-8">
  <Card.Root class="w-full max-w-md">
    <Card.Header>
      <Card.Title class="flex items-center gap-2 text-sm">
        <History class="size-4" aria-hidden="true" />
        Recover unsaved work?
      </Card.Title>
      <Card.Description class="text-xs">
        Aurora autosaved
        <span class="text-foreground font-mono">{offer.name}</span>{#if savedAt}
          on {savedAt}{/if}. Those changes are not in any saved file.
      </Card.Description>
    </Card.Header>
    <Card.Footer class="justify-end gap-2">
      <Button variant="ghost" size="sm" onclick={() => aurora.respondToRecovery(false)}>
        Discard it
      </Button>
      <Button size="sm" onclick={() => aurora.respondToRecovery(true)}>Recover</Button>
    </Card.Footer>
  </Card.Root>
</div>
