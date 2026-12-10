<script lang="ts">
	import { ToggleGroup as ToggleGroupPrimitive } from "bits-ui";
	import { cn } from "$lib/utils.js";
	import {
		toggleVariants,
		type ToggleSize,
		type ToggleVariant,
	} from "./toggle-group.svelte";

	let {
		ref = $bindable(null),
		class: className,
		variant = "default",
		size = "default",
		...restProps
	}: ToggleGroupPrimitive.ItemProps & {
		variant?: ToggleVariant;
		size?: ToggleSize;
	} = $props();
</script>

<ToggleGroupPrimitive.Item
	bind:ref
	data-slot="toggle-group-item"
	data-variant={variant}
	data-size={size}
	class={cn(toggleVariants({ variant, size }), className)}
	{...restProps}
/>
