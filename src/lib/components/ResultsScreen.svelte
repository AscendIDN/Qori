<script lang="ts">
	import { onMount } from 'svelte';
	import {
		ExternalLink,
		Bookmark,
		Globe,
		Image,
		Film,
		Newspaper,
		Check,
		MoreVertical,
		Copy
	} from 'lucide-svelte';
	import type { DocumentItem, SearchFilter, SearchMode } from '../types';
	import { api } from '../api';

	let {
		results = [],
		query = '',
		mode = 'hybrid',
		category = 'general',
		modeUsed = 'hybrid',
		fallbackMessage = null,
		durationMs = 0,
		totalCount = 0,
		isLoading = false,
		onSearchAgain = (q: string, m: SearchMode, f: SearchFilter) => {},
		onOpenWebTab = (url: string, title: string) => {},
		onBackToHome = () => {}
	}: {
		results: DocumentItem[];
		query: string;
		mode: SearchMode;
		category?: 'general' | 'images' | 'videos' | 'news';
		modeUsed?: string;
		fallbackMessage?: string | null;
		durationMs: number;
		totalCount: number;
		isLoading?: boolean;
		onSearchAgain?: (q: string, m: SearchMode, f: SearchFilter) => void;
		onOpenWebTab?: (url: string, title: string) => void;
		onBackToHome?: () => void;
	} = $props();

	let selectedIndex = $state(0);
	let keyboardNavActive = $state(false);
	let copiedId = $state<number | null>(null);
	let openMenuId = $state<number | null>(null);
	let failedFavicons = $state<Record<string, boolean>>({});

	const activeCategory = $derived.by((): 'Semua' | 'Gambar' | 'Video' | 'Berita' => {
		if (category === 'images') return 'Gambar';
		if (category === 'videos') return 'Video';
		if (category === 'news') return 'Berita';
		return 'Semua';
	});

	function switchCategory(cat: 'Semua' | 'Gambar' | 'Video' | 'Berita') {
		if (activeCategory === cat) return;
		selectedIndex = 0;
		keyboardNavActive = false;
		openMenuId = null;
		const categoryMap: Record<
			'Semua' | 'Gambar' | 'Video' | 'Berita',
			'general' | 'images' | 'videos' | 'news'
		> = {
			Semua: 'general',
			Gambar: 'images',
			Video: 'videos',
			Berita: 'news'
		};
		onSearchAgain(query, mode, { category: categoryMap[cat] });
	}

	const filteredResults = $derived.by(() => results);

	const KNOWN_SITE_NAMES: Record<string, string> = {
		'play.google.com': 'Google Play',
		'support.google.com': 'Google Help',
		'docs.google.com': 'Google Docs',
		'google.com': 'Google',
		'youtube.com': 'YouTube',
		'music.youtube.com': 'YouTube Music',
		'apps.apple.com': 'Apple',
		'apple.com': 'Apple',
		'wikipedia.org': 'Wikipedia',
		'wikimedia.org': 'Wikimedia Commons',
		'github.com': 'GitHub',
		'gitlab.com': 'GitLab',
		'stackoverflow.com': 'Stack Overflow',
		'reddit.com': 'Reddit',
		'facebook.com': 'Facebook',
		'instagram.com': 'Instagram',
		'x.com': 'X',
		'twitter.com': 'X (Twitter)',
		'linkedin.com': 'LinkedIn',
		'medium.com': 'Medium',
		'crates.io': 'crates.io',
		'docs.rs': 'Docs.rs',
		'npmjs.com': 'npm',
		'mozilla.org': 'MDN Web Docs'
	};

	function getHostname(urlStr: string): string {
		try {
			return new URL(urlStr).hostname.toLowerCase();
		} catch {
			return '';
		}
	}

	function getSiteName(doc: DocumentItem): string {
		const host = getHostname(doc.url);
		if (!host) return doc.source_label || 'Local Document';

		const cleanHost = host.replace(/^www\./, '');
		if (KNOWN_SITE_NAMES[cleanHost]) return KNOWN_SITE_NAMES[cleanHost];

		for (const [domain, label] of Object.entries(KNOWN_SITE_NAMES)) {
			if (cleanHost === domain || cleanHost.endsWith(`.${domain}`)) {
				return label;
			}
		}

		const parts = cleanHost.split('.');
		if (parts.length >= 2) {
			const sld =
				parts.length >= 3 && ['co', 'ac', 'go', 'or', 'web', 'net'].includes(parts[parts.length - 2])
					? parts[parts.length - 3]
					: parts[parts.length - 2];
			const tld = parts.slice(parts.indexOf(sld) + 1).join('.');
			const capitalized = sld.charAt(0).toUpperCase() + sld.slice(1);
			if (tld === 'id' || tld.endsWith('.id')) {
				return `${capitalized}.${tld}`;
			}
			return capitalized;
		}

		return cleanHost;
	}

	function formatBreadcrumbUrl(urlStr: string): string {
		try {
			const u = new URL(urlStr);
			const origin = `${u.protocol}//${u.hostname}`;
			const segments = u.pathname
				.split('/')
				.filter(Boolean)
				.slice(0, 3)
				.map((seg) => {
					try {
						return decodeURIComponent(seg).replace(/[-_]+/g, ' ');
					} catch {
						return seg;
					}
				})
				.filter((seg) => seg.length <= 28);

			if (segments.length === 0) return origin;
			return `${origin} › ${segments.join(' › ')}`;
		} catch {
			return urlStr;
		}
	}

	function getFaviconUrl(urlStr: string): string | null {
		const host = getHostname(urlStr);
		if (!host) return null;
		return `https://www.google.com/s2/favicons?domain=${encodeURIComponent(host)}&sz=64`;
	}

	async function togglePin(doc: DocumentItem) {
		const nextPinned = !doc.pinned;
		doc.pinned = nextPinned;
		openMenuId = null;
		await api.pinDocument(doc.id, nextPinned);
	}

	function openDoc(doc: DocumentItem) {
		openMenuId = null;
		onOpenWebTab(doc.url, doc.title || doc.url);
	}

	function openExternal(doc: DocumentItem) {
		openMenuId = null;
		api.openDocument(doc.url);
	}

	function copyUrl(doc: DocumentItem) {
		navigator.clipboard.writeText(doc.url);
		copiedId = doc.id;
		setTimeout(() => {
			if (copiedId === doc.id) copiedId = null;
			if (openMenuId === doc.id) openMenuId = null;
		}, 900);
	}

	function handleKeydown(e: KeyboardEvent) {
		if (e.key === 'Escape' && openMenuId !== null) {
			e.preventDefault();
			openMenuId = null;
			return;
		}

		if (
			document.activeElement?.tagName === 'INPUT' ||
			document.activeElement?.tagName === 'TEXTAREA'
		) {
			return;
		}

		if (e.key === 'j') {
			e.preventDefault();
			keyboardNavActive = true;
			selectedIndex = Math.min(filteredResults.length - 1, selectedIndex + 1);
			scrollSelectedIntoView();
		} else if (e.key === 'k') {
			e.preventDefault();
			keyboardNavActive = true;
			selectedIndex = Math.max(0, selectedIndex - 1);
			scrollSelectedIntoView();
		} else if (e.key === 'Enter' && keyboardNavActive) {
			e.preventDefault();
			if (filteredResults[selectedIndex]) {
				openDoc(filteredResults[selectedIndex]);
			}
		}
	}

	function handleWindowClick() {
		if (openMenuId !== null) {
			openMenuId = null;
		}
	}

	function scrollSelectedIntoView() {
		setTimeout(() => {
			const el = document.getElementById(`result-item-${selectedIndex}`);
			el?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
		}, 20);
	}

	onMount(() => {
		window.addEventListener('keydown', handleKeydown);
		window.addEventListener('click', handleWindowClick);
		return () => {
			window.removeEventListener('keydown', handleKeydown);
			window.removeEventListener('click', handleWindowClick);
		};
	});
</script>

<div class="w-full pb-24 select-none">
	<div class="mr-auto w-full max-w-5xl px-5 sm:px-10 md:px-14 py-5">
		<main class="w-full">
			<!-- Category Filter Tabs -->
			<div class="mb-4 flex items-center gap-2 overflow-x-auto pb-1 text-xs no-scrollbar">
				{#each [
					{ id: 'Semua', label: 'All Results', icon: Globe },
					{ id: 'Gambar', label: 'Images', icon: Image },
					{ id: 'Video', label: 'Videos', icon: Film },
					{ id: 'Berita', label: 'News', icon: Newspaper }
				] as cat}
					{@const isActive = activeCategory === cat.id}
					<button
						onclick={() => switchCategory(cat.id as 'Semua' | 'Gambar' | 'Video' | 'Berita')}
						class={`flex items-center gap-2 px-3.5 py-1.5 rounded-full text-xs font-medium transition-colors ${
							isActive
								? 'bg-[var(--accent)] text-white font-semibold'
								: 'text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-white/[0.06]'
						}`}
					>
						<cat.icon class="h-3.5 w-3.5" aria-hidden="true" />
						<span>{cat.label}</span>
					</button>
				{/each}
			</div>

			<!-- Subtle Results Stats Line -->
			{#if !isLoading}
				<div class="mb-6 flex flex-wrap items-center gap-2 text-xs text-[var(--text-faint)]">
					<span>About {filteredResults.length} results ({durationMs} ms)</span>
					{#if modeUsed && modeUsed !== mode}
						<span>·</span>
						<span class="text-[var(--text-dim)]">Mode: {modeUsed}</span>
					{/if}
				</div>
			{/if}

			{#if fallbackMessage}
				<div class="mb-6 max-w-[652px] text-xs text-amber-300/90">
					{fallbackMessage}
				</div>
			{/if}

			{#if isLoading}
				<!-- Clean Borderless Loading Skeleton -->
				<div class="flex max-w-[652px] flex-col gap-7 pt-2 animate-pulse">
					{#each [1, 2, 3, 4] as _}
						<div class="space-y-2.5">
							<div class="flex items-center gap-3">
								<div class="h-7 w-7 rounded-full bg-white/10 shrink-0"></div>
								<div class="space-y-1.5">
									<div class="h-3 w-28 rounded bg-white/10"></div>
									<div class="h-2.5 w-48 rounded bg-white/[0.06]"></div>
								</div>
							</div>
							<div class="h-5 w-3/4 rounded bg-white/15"></div>
							<div class="space-y-1.5 pt-0.5">
								<div class="h-3.5 w-full rounded bg-white/[0.08]"></div>
								<div class="h-3.5 w-5/6 rounded bg-white/[0.08]"></div>
							</div>
						</div>
					{/each}
				</div>
			{:else if filteredResults.length === 0}
				<!-- Clean Borderless Empty State -->
				<div class="max-w-[652px] py-8 text-left">
					<p class="text-base font-medium text-[var(--text)]">
						Tidak ditemukan hasil untuk <span class="font-semibold">"{query}"</span>
					</p>
					<ul class="mt-3 list-disc space-y-1.5 pl-5 text-sm text-[var(--text-dim)]">
						<li>Pastikan semua kata dieja dengan benar.</li>
						<li>Coba gunakan kata kunci lain yang lebih umum.</li>
						<li>Periksa koneksi internet atau sumber lokal pada menu Sources.</li>
					</ul>
					<button
						onclick={onBackToHome}
						class="mt-6 rounded-full bg-[var(--accent)] px-5 py-2 text-xs font-semibold text-white hover:bg-[var(--accent-hover)] transition-colors"
					>
						Kembali ke Start Page
					</button>
				</div>
			{:else if activeCategory === 'Gambar'}
				<!-- Clean Image Gallery View (No Heavy Card Boxes) -->
				<div class="grid grid-cols-2 gap-x-4 gap-y-6 sm:grid-cols-3 md:grid-cols-4">
					{#each filteredResults as doc, i}
						{@const imageSrc = doc.img_src || doc.thumbnail}
						<div
							id={`result-item-${i}`}
							onclick={() => openDoc(doc)}
							role="button"
							tabindex="0"
							onkeydown={(e) => {
								if (e.key === 'Enter') openDoc(doc);
							}}
							class="group flex flex-col cursor-pointer"
						>
							<div class="relative aspect-[16/11] w-full overflow-hidden rounded-[10px] bg-[var(--surface-hover)]">
								{#if imageSrc}
									<img
										src={imageSrc}
										alt={doc.title || 'Search image result'}
										width="320"
										height="220"
										loading="lazy"
										class="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.03]"
									/>
								{:else}
									<div class="flex h-full w-full items-center justify-center text-[var(--text-faint)]">
										<Image class="h-7 w-7" aria-hidden="true" />
									</div>
								{/if}
							</div>
							<div class="mt-1.5 px-0.5">
								<div class="truncate text-[11px] text-[var(--text-dim)]">
									{getSiteName(doc)}
								</div>
								<div class="truncate text-xs text-[var(--text)] group-hover:underline mt-0.5">
									{doc.title || doc.url}
								</div>
							</div>
						</div>
					{/each}
				</div>
			{:else if activeCategory === 'Video'}
				<!-- Clean Borderless Video Results -->
				<div class="flex max-w-[652px] flex-col gap-7">
					{#each filteredResults as doc, i}
						{@const videoThumb = doc.thumbnail || doc.img_src}
						{@const host = getHostname(doc.url)}
						{@const favUrl = getFaviconUrl(doc.url)}
						{@const isSelected = keyboardNavActive && i === selectedIndex}
						<article
							id={`result-item-${i}`}
							class={`group relative ${isSelected ? 'pl-3 border-l-2 border-[var(--accent)]' : ''}`}
						>
							<!-- Site Attribution Row -->
							<div class="flex items-center gap-3">
								<div class="flex h-7 w-7 shrink-0 items-center justify-center overflow-hidden rounded-full bg-white/[0.08]">
									{#if favUrl && !failedFavicons[host]}
										<img
											src={favUrl}
											alt=""
											width="18"
											height="18"
											loading="lazy"
											class="h-[18px] w-[18px] rounded-full object-contain"
											onerror={() => (failedFavicons[host] = true)}
										/>
									{:else}
										<Film class="h-3.5 w-3.5 text-[var(--text-dim)]" aria-hidden="true" />
									{/if}
								</div>
								<div class="min-w-0 flex-1">
									<div class="truncate text-[14px] leading-[18px] text-[var(--text)]">
										{getSiteName(doc)}
									</div>
									<div class="truncate text-[12px] leading-[16px] text-[var(--text-dim)]">
										{formatBreadcrumbUrl(doc.url)}
									</div>
								</div>
							</div>

							<!-- Video Title Link -->
							<button
								onclick={() => openDoc(doc)}
								class="mt-1.5 block w-full text-left text-[20px] leading-[1.3] font-normal text-[var(--serp-link)] hover:underline"
							>
								{doc.title || doc.url}
							</button>

							<!-- Thumbnail + Snippet Row -->
							<div class="mt-2.5 flex flex-col gap-3.5 sm:flex-row sm:items-start">
								<button
									onclick={() => openDoc(doc)}
									class="relative aspect-video w-full shrink-0 overflow-hidden rounded-[10px] bg-[var(--surface-hover)] sm:w-40"
									aria-label={`Play ${doc.title}`}
								>
									{#if videoThumb}
										<img
											src={videoThumb}
											alt={doc.title}
											width="160"
											height="90"
											loading="lazy"
											class="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.03]"
										/>
									{:else}
										<div class="flex h-full w-full items-center justify-center text-[var(--text-faint)]">
											<Film class="h-6 w-6" aria-hidden="true" />
										</div>
									{/if}
									{#if doc.published_date}
										<span class="absolute bottom-1.5 right-1.5 rounded bg-black/80 px-1.5 py-0.5 font-mono text-[10px] font-medium text-white">
											{doc.published_date}
										</span>
									{/if}
								</button>

								<div class="min-w-0 flex-1 text-[14px] leading-[1.58] text-[var(--serp-snippet)]">
									{#if doc.description}
										<p class="line-clamp-3">{doc.description}</p>
									{/if}
								</div>
							</div>
						</article>
					{/each}
				</div>
			{:else}
				<!-- Clean Borderless Web & Library Results (Google SERP Style) -->
				<div class="flex max-w-[652px] flex-col gap-7">
					{#each filteredResults as doc, i}
						{@const host = getHostname(doc.url)}
						{@const favUrl = getFaviconUrl(doc.url)}
						{@const siteName = getSiteName(doc)}
						{@const isSelected = keyboardNavActive && i === selectedIndex}
						<article
							id={`result-item-${i}`}
							class={`group relative select-text ${isSelected ? 'pl-3 border-l-2 border-[var(--accent)]' : ''}`}
						>
							<!-- Row 1: Circular Favicon + Site Name + Breadcrumb URL + Three-Dots Action Menu -->
							<div class="flex items-center gap-3">
								<button
									onclick={() => openDoc(doc)}
									tabindex="-1"
									aria-hidden="true"
									class="flex h-7 w-7 shrink-0 items-center justify-center overflow-hidden rounded-full bg-white/[0.08]"
								>
									{#if favUrl && !failedFavicons[host]}
										<img
											src={favUrl}
											alt=""
											width="18"
											height="18"
											loading="lazy"
											class="h-[18px] w-[18px] rounded-full object-contain"
											onerror={() => (failedFavicons[host] = true)}
										/>
									{:else}
										<span class="text-xs font-semibold text-[var(--text-dim)]">
											{siteName.charAt(0).toUpperCase()}
										</span>
									{/if}
								</button>

								<div class="min-w-0 flex-1">
									<div class="flex items-center gap-1.5">
										<span class="truncate text-[14px] leading-[18px] font-normal text-[var(--text)]">
											{siteName}
										</span>
										{#if doc.pinned}
											<Bookmark class="h-3 w-3 shrink-0 text-[var(--serp-link)] fill-current" aria-label="Pinned" />
										{/if}
									</div>

									<div class="flex items-center gap-1">
										<button
											onclick={() => openDoc(doc)}
											tabindex="-1"
											class="truncate text-left text-[12px] leading-[18px] text-[var(--text-dim)] max-w-[460px]"
										>
											{formatBreadcrumbUrl(doc.url)}
										</button>

										<!-- Three-dots Menu Trigger -->
										<div class="relative shrink-0">
											<button
												onclick={(e) => {
													e.stopPropagation();
													openMenuId = openMenuId === doc.id ? null : doc.id;
												}}
												class="flex h-6 w-6 items-center justify-center rounded-full text-[var(--text-dim)] hover:bg-white/10 hover:text-[var(--text)] transition-colors"
												title="More options"
												aria-label={`More options for ${doc.title || siteName}`}
											>
												<MoreVertical class="h-3.5 w-3.5" aria-hidden="true" />
											</button>

											{#if openMenuId === doc.id}
												<!-- svelte-ignore a11y_click_events_have_key_events -->
												<!-- svelte-ignore a11y_no_static_element_interactions -->
												<div
													onclick={(e) => e.stopPropagation()}
													class="absolute left-0 top-7 z-40 w-48 rounded-[var(--radius-md)] bg-[var(--surface)] border border-[var(--border-strong)] p-1.5 shadow-[var(--shadow-popover)] text-xs text-[var(--text)] select-none"
												>
													<button
														onclick={() => copyUrl(doc)}
														class="flex w-full items-center gap-2.5 rounded-[var(--radius-sm)] px-2.5 py-2 text-left hover:bg-[var(--surface-hover)] transition-colors"
													>
														{#if copiedId === doc.id}
															<Check class="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
															<span class="text-emerald-400 font-medium">Link copied</span>
														{:else}
															<Copy class="h-3.5 w-3.5 text-[var(--text-dim)]" aria-hidden="true" />
															<span>Copy link</span>
														{/if}
													</button>

													<button
														onclick={() => togglePin(doc)}
														class="flex w-full items-center gap-2.5 rounded-[var(--radius-sm)] px-2.5 py-2 text-left hover:bg-[var(--surface-hover)] transition-colors"
													>
														<Bookmark
															class={`h-3.5 w-3.5 ${doc.pinned ? 'text-[var(--serp-link)] fill-current' : 'text-[var(--text-dim)]'}`}
															aria-hidden="true"
														/>
														<span>{doc.pinned ? 'Remove bookmark' : 'Save bookmark'}</span>
													</button>

													<button
														onclick={() => openExternal(doc)}
														class="flex w-full items-center gap-2.5 rounded-[var(--radius-sm)] px-2.5 py-2 text-left hover:bg-[var(--surface-hover)] transition-colors"
													>
														<ExternalLink class="h-3.5 w-3.5 text-[var(--text-dim)]" aria-hidden="true" />
														<span>Open in default browser</span>
													</button>
												</div>
											{/if}
										</div>
									</div>
								</div>
							</div>

							<!-- Row 2: Clean Result Title Link -->
							<h3 class="mt-1.5">
								<button
									onclick={() => openDoc(doc)}
									class="text-left text-[20px] leading-[1.3] font-normal text-[var(--serp-link)] hover:underline"
								>
									{doc.title || doc.url}
								</button>
							</h3>

							<!-- Row 3: Clean Readable Snippet (Bolded Keyword Match, No Yellow Box) -->
							{#if doc.snippet}
								<div class="snippet-content mt-1 line-clamp-3 text-[14px] leading-[1.58] text-[var(--serp-snippet)]">
									{#if doc.published_date}
										<span class="text-[var(--text-dim)]">{doc.published_date} · </span>
									{/if}
									{@html doc.snippet}
								</div>
							{:else if doc.description}
								<p class="mt-1 line-clamp-3 text-[14px] leading-[1.58] text-[var(--serp-snippet)]">
									{#if doc.published_date}
										<span class="text-[var(--text-dim)]">{doc.published_date} · </span>
									{/if}
									{doc.description}
								</p>
							{/if}

							<!-- Row 4: Clean Indented Sitelinks (No Card Boxes) -->
							{#if doc.sub_pages && doc.sub_pages.length > 0}
								<div class="mt-3.5 grid grid-cols-1 gap-x-8 gap-y-3 pl-4 sm:grid-cols-2 sm:pl-6">
									{#each doc.sub_pages as branch}
										<div class="min-w-0">
											<button
												onclick={() => onOpenWebTab(branch.url, branch.title)}
												class="block max-w-full truncate text-left text-[15px] leading-snug font-normal text-[var(--serp-link)] hover:underline"
											>
												{branch.title}
											</button>
											{#if branch.snippet}
												<div class="snippet-content mt-0.5 line-clamp-1 text-[12px] text-[var(--text-dim)]">
													{@html branch.snippet}
												</div>
											{/if}
										</div>
									{/each}
								</div>
							{/if}
						</article>
					{/each}
				</div>
			{/if}
		</main>
	</div>
</div>
