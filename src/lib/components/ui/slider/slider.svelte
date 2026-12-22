<script lang="ts">
	import { Slider as SliderPrimitive } from "bits-ui";
	import { cn, type WithoutChildrenOrChild } from "$lib/utils.js";

	type SingleRootProps = WithoutChildrenOrChild<
		Extract<SliderPrimitive.RootProps, { type: "single" }>
	>;

	let {
		ref = $bindable(null),
		class: className,
		value = $bindable(0),
		thumbLabel,
		...restProps
	}: Omit<SingleRootProps, "type"> & {
		/** aria-label für den Thumb (Slider ist tastaturbedienbar). */
		thumbLabel?: string;
	} = $props();
</script>

<SliderPrimitive.Root
	bind:ref
	bind:value
	type="single"
	data-slot="slider"
	class={cn(
		"relative flex w-full touch-none items-center select-none data-disabled:opacity-50",
		className
	)}
	{...restProps}
>
	{#snippet children({ thumbItems })}
		<span
			data-slot="slider-track"
			class="bg-primary/20 relative h-1.5 w-full grow overflow-hidden rounded-full"
		>
			<SliderPrimitive.Range
				data-slot="slider-range"
				class="bg-primary absolute h-full"
			/>
		</span>
		{#each thumbItems as thumb (thumb.index)}
			<SliderPrimitive.Thumb
				data-slot="slider-thumb"
				index={thumb.index}
				aria-label={thumbLabel}
				class="border-primary bg-background ring-ring/50 block size-4 rounded-full border shadow transition-colors focus-visible:ring-2 focus-visible:outline-hidden disabled:pointer-events-none disabled:opacity-50"
			/>
		{/each}
	{/snippet}
</SliderPrimitive.Root>
