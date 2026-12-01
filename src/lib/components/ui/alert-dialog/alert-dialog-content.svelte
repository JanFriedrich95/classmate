<script lang="ts">
	import { AlertDialog as AlertDialogPrimitive } from "bits-ui";
	import { cn, type WithoutChildrenOrChild } from "$lib/utils.js";
	import AlertDialogOverlay from "./alert-dialog-overlay.svelte";
	import AlertDialogPortal from "./alert-dialog-portal.svelte";
	import type { ComponentProps, Snippet } from "svelte";

	let {
		ref = $bindable(null),
		class: className,
		portalProps,
		children,
		...restProps
	}: WithoutChildrenOrChild<AlertDialogPrimitive.ContentProps> & {
		portalProps?: WithoutChildrenOrChild<ComponentProps<typeof AlertDialogPortal>>;
		children: Snippet;
	} = $props();
</script>

<AlertDialogPortal {...portalProps}>
	<AlertDialogOverlay />
	<AlertDialogPrimitive.Content
		bind:ref
		data-slot="alert-dialog-content"
		class="pointer-events-none fixed inset-0 z-50 flex overflow-y-auto p-4 duration-200 data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0"
		{...restProps}
	>
		<div
			data-slot="alert-dialog-panel"
			class={cn(
				"bg-popover text-popover-foreground pointer-events-auto relative m-auto grid w-full max-w-[calc(100%-2rem)] max-h-[calc(100%-2rem)] gap-4 overflow-y-auto rounded-lg border p-6 shadow-lg sm:max-w-lg",
				className
			)}
		>
			{@render children?.()}
		</div>
	</AlertDialogPrimitive.Content>
</AlertDialogPortal>
