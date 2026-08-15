<script lang="ts">
	import { Dialog as DialogPrimitive } from "bits-ui";
	import { cn } from "$lib/utils.js";

	let {
		ref = $bindable(null),
		class: className,
		children,
		...restProps
	}: DialogPrimitive.ContentProps = $props();
</script>

<DialogPrimitive.Content
	bind:ref
	data-slot="dialog-content"
	class={cn(
		"border-border bg-popover text-popover-foreground fixed top-1/2 left-1/2 z-50 w-80 -translate-x-1/2 -translate-y-1/2 rounded-lg border p-4 shadow-lg",
		className
	)}
	{...restProps}
>
	{@render children?.()}
</DialogPrimitive.Content>
