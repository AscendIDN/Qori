<script lang="ts">
	export type WallpaperId =
		| 'dark-obsidian'
		| 'dark-midnight'
		| 'dark-emerald'
		| 'light-clean'
		| 'light-breeze'
		| 'solid'
		// legacy aliases for backward compatibility
		| 'dark-lavender'
		| 'light-pastel'
		| 'light-golden';

	let {
		wallpaper = 'dark-obsidian',
		theme = 'dark',
		dim = 0,
		blur = 0,
		customColor = ''
	}: {
		wallpaper?: WallpaperId;
		theme?: 'dark' | 'light';
		dim?: number; // 0 - 80%
		blur?: number; // 0 - 24px
		customColor?: string;
	} = $props();

	// Resolve active wallpaper cleanly, mapping legacy names to modern Obsidian presets
	let activeWallpaper = $derived.by(() => {
		if (wallpaper === 'solid') return 'solid';
		if (wallpaper === 'dark-lavender') return 'dark-obsidian';
		if (wallpaper === 'light-pastel' || wallpaper === 'light-golden') return 'light-clean';
		if (theme === 'light' && (wallpaper.startsWith('dark-') || wallpaper === 'dark-obsidian')) {
			return 'light-clean';
		}
		if (theme === 'dark' && (wallpaper.startsWith('light-') || wallpaper === 'light-clean')) {
			return 'dark-obsidian';
		}
		return wallpaper;
	});
</script>

<div class="pointer-events-none fixed -inset-[2px] z-0 overflow-hidden select-none" aria-hidden="true">
	<!-- Background Wallpaper Base -->
	<div
		class="absolute inset-0 transition-all duration-700 ease-out"
		style={`filter: blur(${blur}px); transform: scale(1.02);`}
	>
		{#if activeWallpaper === 'solid'}
			<div
				class="h-full w-full"
				style={`background-color: ${customColor || (theme === 'dark' ? '#0A0B0E' : '#FAFAFA')};`}
			></div>
		{:else if activeWallpaper === 'dark-obsidian'}
			<!-- Dark Editorial Obsidian (Pure Near-Black with subtle depth, no purple slime) -->
			<div class="h-full w-full bg-[#0A0B0E] relative overflow-hidden">
				<!-- Ultra-subtle architectural vignette -->
				<div
					class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 h-[75vw] w-[75vw] rounded-full bg-[#12141C]/35 blur-[140px]"
				></div>
			</div>
		{:else if activeWallpaper === 'dark-midnight'}
			<!-- Stealth Titanium Dark Slate -->
			<div class="h-full w-full bg-[#080A10] relative overflow-hidden">
				<div
					class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 h-[70vw] w-[70vw] rounded-full bg-[#0E131F]/40 blur-[130px]"
				></div>
			</div>
		{:else if activeWallpaper === 'dark-emerald'}
			<!-- Cybernetic Deep Slate -->
			<div class="h-full w-full bg-[#070D0E] relative overflow-hidden">
				<div
					class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 h-[70vw] w-[70vw] rounded-full bg-[#0B171A]/40 blur-[130px]"
				></div>
			</div>
		{:else if activeWallpaper === 'light-clean'}
			<!-- Clean Editorial Paper Light -->
			<div class="h-full w-full bg-[#F8F9FA] relative overflow-hidden">
				<div
					class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 h-[70vw] w-[70vw] rounded-full bg-[#E5E7EB]/40 blur-[120px]"
				></div>
			</div>
		{:else if activeWallpaper === 'light-breeze'}
			<!-- Architectural Cool Light -->
			<div class="h-full w-full bg-[#F5F5F7] relative overflow-hidden">
				<div
					class="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 h-[70vw] w-[70vw] rounded-full bg-[#E0E2EC]/45 blur-[120px]"
				></div>
			</div>
		{/if}
	</div>

	<!-- Dim overlay adjustable from Settings -->
	{#if dim > 0}
		<div
			class="absolute inset-0 bg-black transition-opacity duration-300"
			style={`opacity: ${dim / 100};`}
		></div>
	{/if}

	<!-- Subtle WCAG AA Contrast Scrim -->
	<div
		class={`absolute inset-0 transition-opacity duration-300 ${
			theme === 'dark' ? 'bg-black/15' : 'bg-white/10'
		}`}
	></div>
</div>
