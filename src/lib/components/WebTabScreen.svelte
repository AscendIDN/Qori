<script lang="ts" module>
	const appliedNavSeqByTab = new Map<string, number>();

	export function clearAppliedNavSeq(tabId: string) {
		appliedNavSeqByTab.delete(tabId);
	}
</script>

<script lang="ts">
	import { onMount } from 'svelte';
	import {
		Globe,
		ExternalLink,
		RotateCw,
		Copy,
		Check,
		ShieldCheck,
		ArrowLeft,
		ChevronLeft,
		ChevronRight
	} from 'lucide-svelte';
	import { api } from '../api';

	let {
		tabId = '',
		url = '',
		title = '',
		isLoading = false,
		navSeq = 0,
		occluded = false,
		onClose = () => {}
	}: {
		tabId: string;
		url: string;
		title: string;
		isLoading?: boolean;
		navSeq?: number;
		occluded?: boolean;
		onClose?: () => void;
	} = $props();

	const isNativeWebview = api.isTauri();

	let viewportEl = $state<HTMLDivElement | null>(null);
	let iframeEl = $state<HTMLIFrameElement | null>(null);
	let isCopied = $state(false);
	let iframeLoading = $state(true);
	let mountedReady = $state(false);

	let effectiveLoading = $derived(isNativeWebview ? isLoading : iframeLoading);

	let displayHost = $derived.by(() => {
		try {
			return new URL(url).hostname.replace(/^www\./, '');
		} catch {
			return url;
		}
	});

	function measureBounds() {
		if (!viewportEl) return null;
		const rect = viewportEl.getBoundingClientRect();
		if (rect.width < 2 || rect.height < 2) return null;
		return {
			x: Math.round(rect.left),
			y: Math.round(rect.top),
			width: Math.round(rect.width),
			height: Math.round(rect.height)
		};
	}

	async function syncNativeBounds() {
		if (!isNativeWebview || !tabId) return;
		const b = measureBounds();
		if (!b) return;
		await api.webtabSetBounds(tabId, b.x, b.y, b.width, b.height);
	}

	function reloadPage() {
		if (isNativeWebview) {
			api.webtabAction(tabId, 'reload');
		} else if (iframeEl) {
			iframeLoading = true;
			iframeEl.src = url;
		}
	}

	function goBackInPage() {
		if (isNativeWebview) {
			api.webtabAction(tabId, 'back');
		}
	}

	function goForwardInPage() {
		if (isNativeWebview) {
			api.webtabAction(tabId, 'forward');
		}
	}

	function copyUrl() {
		navigator.clipboard.writeText(url);
		isCopied = true;
		setTimeout(() => {
			isCopied = false;
		}, 2000);
	}

	function openInSystemBrowser() {
		api.openDocument(url);
	}

	// Keep native child webview visibility synced when overlays/popovers open or close
	$effect(() => {
		if (!isNativeWebview || !mountedReady || !tabId) return;
		api.webtabSetVisible(tabId, !occluded);
	});

	// Handle explicit user URL navigations while already mounted on this web tab
	$effect(() => {
		const seq = navSeq;
		const targetUrl = url;
		if (!isNativeWebview || !mountedReady || !tabId || !targetUrl) return;
		if (appliedNavSeqByTab.get(tabId) !== seq) {
			appliedNavSeqByTab.set(tabId, seq);
			api.webtabNavigate(tabId, targetUrl);
		}
	});

	onMount(() => {
		if (!isNativeWebview) return;

		let disposed = false;
		let resizeObserver: ResizeObserver | null = null;

		const initChildWebview = async () => {
			// Ensure layout frame has settled before measuring bounds
			await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
			if (disposed || !viewportEl) return;

			const b = measureBounds() ?? {
				x: 64,
				y: 128,
				width: Math.max(320, window.innerWidth - 64),
				height: Math.max(240, window.innerHeight - 128)
			};

			const shouldNavigate = appliedNavSeqByTab.get(tabId) !== navSeq;
			appliedNavSeqByTab.set(tabId, navSeq);

			await api.webtabOpen({
				tabId,
				url,
				x: b.x,
				y: b.y,
				width: b.width,
				height: b.height,
				navigateIfExists: shouldNavigate,
				visible: !occluded
			});

			if (!disposed) {
				mountedReady = true;
				syncNativeBounds();
			}
		};

		initChildWebview();

		if (viewportEl && typeof ResizeObserver !== 'undefined') {
			resizeObserver = new ResizeObserver(() => {
				if (!disposed) syncNativeBounds();
			});
			resizeObserver.observe(viewportEl);
		}

		const handleWindowResize = () => {
			if (!disposed) syncNativeBounds();
		};
		window.addEventListener('resize', handleWindowResize);

		return () => {
			disposed = true;
			mountedReady = false;
			resizeObserver?.disconnect();
			window.removeEventListener('resize', handleWindowResize);
			api.webtabSetVisible(tabId, false);
		};
	});
</script>

<div class="relative flex h-[calc(100vh-92px)] w-full flex-col overflow-hidden bg-[var(--bg)]">
	<!-- Compact Browser Tab Sub-Bar -->
	<div
		class="flex h-9 w-full shrink-0 items-center justify-between border-b border-[var(--border)] bg-[var(--chrome-surface)] px-3 text-xs select-none"
	>
		<!-- Left: Exit to Search/Results + In-Page Back/Forward + Engine Status -->
		<div class="flex items-center gap-1.5">
			<button
				onclick={onClose}
				class="flex items-center gap-1.5 rounded-[var(--radius-sm)] px-2.5 py-1 text-xs font-semibold text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-[var(--surface-hover)] transition-colors"
				title="Return to search results"
			>
				<ArrowLeft class="h-3.5 w-3.5" />
				<span>Back</span>
			</button>

			{#if isNativeWebview}
				<div class="mx-0.5 h-3.5 w-[1px] bg-[var(--border)]"></div>
				<button
					onclick={goBackInPage}
					class="flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-dim)] hover:bg-[var(--surface-hover)] hover:text-[var(--text)] transition-colors"
					title="Back in website"
					aria-label="Back in website"
				>
					<ChevronLeft class="h-3.5 w-3.5" />
				</button>
				<button
					onclick={goForwardInPage}
					class="flex h-6 w-6 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-dim)] hover:bg-[var(--surface-hover)] hover:text-[var(--text)] transition-colors"
					title="Forward in website"
					aria-label="Forward in website"
				>
					<ChevronRight class="h-3.5 w-3.5" />
				</button>
			{/if}

			<div
				class="ml-1 flex items-center gap-1.5 rounded-full bg-emerald-500/10 border border-emerald-500/25 px-2.5 py-0.5 text-[10px] text-emerald-400 font-medium"
			>
				<ShieldCheck class="h-3 w-3" />
				<span>{isNativeWebview ? 'Direct Engine' : 'Web Preview'}</span>
			</div>
		</div>

		<!-- Center: Active URL Indicator -->
		<div
			class="flex max-w-lg items-center gap-2 truncate px-2 font-mono text-[11px] text-[var(--text-dim)]"
		>
			<Globe class="h-3 w-3 shrink-0 text-[var(--accent)]" />
			<span class="truncate">{url}</span>
		</div>

		<!-- Right: Copy, Reload, Open in System Browser -->
		<div class="flex items-center gap-1.5">
			<button
				onclick={copyUrl}
				class="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-dim)] transition-colors hover:bg-[var(--surface-hover)] hover:text-[var(--text)]"
				title="Copy URL"
				aria-label="Copy URL"
			>
				{#if isCopied}
					<Check class="h-3.5 w-3.5 text-emerald-400" />
				{:else}
					<Copy class="h-3.5 w-3.5" />
				{/if}
			</button>

			<button
				onclick={reloadPage}
				class="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-dim)] transition-colors hover:bg-[var(--surface-hover)] hover:text-[var(--text)]"
				title="Reload page"
				aria-label="Reload page"
			>
				<RotateCw class={`h-3.5 w-3.5 ${effectiveLoading ? 'animate-spin text-[var(--accent)]' : ''}`} />
			</button>

			<button
				onclick={openInSystemBrowser}
				class="flex items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text)] hover:bg-[var(--surface-hover)] transition-all"
				title="Open in External System Browser"
			>
				<span>External</span>
				<ExternalLink class="h-3 w-3 text-[var(--text-dim)]" />
			</button>
		</div>
	</div>

	<!-- Thin Loading Bar -->
	{#if effectiveLoading}
		<div class="h-[2px] w-full shrink-0 overflow-hidden bg-[var(--border)]">
			<div class="h-full w-1/3 animate-pulse bg-[var(--accent)]"></div>
		</div>
	{/if}

	<!-- Main Web Content Viewport (Native Tauri Child Webview attaches directly over this rect) -->
	<div bind:this={viewportEl} class="relative flex-1 w-full bg-[#0A0B0E]">
		{#if isNativeWebview}
			<!-- Shown briefly before native child webview HWND covers this area or while occluded by a modal -->
			<div class="flex h-full w-full flex-col items-center justify-center gap-2 text-xs text-[var(--text-dim)]">
				<Globe class="h-5 w-5 text-[var(--text-faint)] animate-pulse" />
				<span class="font-mono text-[11px]">Loading {displayHost}...</span>
			</div>
		{:else}
			<iframe
				bind:this={iframeEl}
				src={url}
				title={title || 'Web View'}
				onload={() => (iframeLoading = false)}
				onerror={() => (iframeLoading = false)}
				class="h-full w-full border-0 bg-white"
				sandbox="allow-same-origin allow-scripts allow-popups allow-forms allow-modals"
			></iframe>
		{/if}
	</div>
</div>
