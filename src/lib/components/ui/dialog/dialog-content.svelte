<script lang="ts">
	import { Dialog as DialogPrimitive } from "bits-ui";
	import XIcon from "@lucide/svelte/icons/x";
	import { cn, type WithoutChildrenOrChild } from "$lib/utils.js";
	import DialogOverlay from "./dialog-overlay.svelte";
	import DialogPortal from "./dialog-portal.svelte";
	import type { ComponentProps, Snippet } from "svelte";

	let {
		ref = $bindable(null),
		class: className,
		portalProps,
		showCloseButton = true,
		children,
		...restProps
	}: WithoutChildrenOrChild<DialogPrimitive.ContentProps> & {
		portalProps?: WithoutChildrenOrChild<ComponentProps<typeof DialogPortal>>;
		showCloseButton?: boolean;
		children: Snippet;
	} = $props();
</script>

<DialogPortal {...portalProps}>
	<DialogOverlay />
	<DialogPrimitive.Content
		bind:ref
		data-slot="dialog-content"
		class="pointer-events-none fixed inset-0 z-50 flex overflow-y-auto p-4 duration-200 data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0"
		{...restProps}
	>
		<div
			data-slot="dialog-panel"
			class={cn(
				"bg-popover text-popover-foreground pointer-events-auto relative m-auto grid w-full max-w-[calc(100vw-2rem)] max-h-[calc(100dvh-2rem)] gap-4 overflow-y-auto rounded-lg border p-6 shadow-lg sm:max-w-lg",
				className
			)}
		>
			{@render children?.()}
			{#if showCloseButton}
				<DialogPrimitive.Close
					data-slot="dialog-close"
					class="ring-offset-popover focus:ring-ring hover:bg-accent hover:text-accent-foreground absolute top-4 right-4 rounded-xs opacity-70 transition-opacity hover:opacity-100 focus:ring-2 focus:ring-offset-2 focus:outline-hidden disabled:pointer-events-none [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4"
				>
					<XIcon />
					<span class="sr-only">Schließen</span>
				</DialogPrimitive.Close>
			{/if}
		</div>
	</DialogPrimitive.Content>
</DialogPortal>
