<script lang="ts">
	import { onMount } from 'svelte';
	import Wallpaper, { type WallpaperId } from '../lib/components/Wallpaper.svelte';
	import Sidebar from '../lib/components/Sidebar.svelte';
	import TopBar from '../lib/components/TopBar.svelte';
	import Navbar from '../lib/components/Navbar.svelte';
	import StartPage from '../lib/components/StartPage.svelte';
	import ResultsScreen from '../lib/components/ResultsScreen.svelte';
	import SettingsScreen from '../lib/components/SettingsScreen.svelte';
	import WebTabScreen, { clearAppliedNavSeq } from '../lib/components/WebTabScreen.svelte';
	import CommandPalette from '../lib/components/CommandPalette.svelte';
	import ManualDocModal from '../lib/components/ManualDocModal.svelte';
	import type {
		SearchMode,
		SearchFilter,
		SearchResponse,
		AppStats,
		DocumentItem,
		BrowserTab
	} from '../lib/types';
	import { api } from '../lib/api';

	let tabs = $state<BrowserTab[]>([
		{ id: 'tab-1', title: 'Start Page', page: 'search', query: '' }
	]);
	let activeTabId = $state('tab-1');
	let activeTab = $derived(tabs.find((t) => t.id === activeTabId) ?? tabs[0]);
	let settingsSection = $state<'general' | 'library' | 'sources'>('general');

	// Appearance & Customization Tokens
	let theme = $state<'dark' | 'light'>('dark');
	let wallpaper = $state<WallpaperId>('dark-obsidian');
	let wallpaperDim = $state(0);
	let wallpaperBlur = $state(0);
	let reduceTransparency = $state(false);

	// Modals & Panels
	let isCommandPaletteOpen = $state(false);
	let isManualModalOpen = $state(false);
	let isNavbarOverlayOpen = $state(false);
	let isAnyOverlayOpen = $derived(
		isCommandPaletteOpen || isManualModalOpen || isNavbarOverlayOpen
	);
	let nextNavSeq = 1;

	// Search State
	let currentQuery = $state('');
	let currentMode = $state<SearchMode>('hybrid');
	let currentCategory = $state<'general' | 'images' | 'videos' | 'news'>('general');
	let searchModeUsed = $state<string>('hybrid');
	let searchFallback = $state<string | null>(null);
	let searchResults = $state<DocumentItem[]>([]);
	let searchDurationMs = $state(0);
	let searchTotal = $state(0);
	let isSearching = $state(false);

	// App Stats
	let stats = $state<AppStats>({
		total_documents: 1985,
		total_sources: 4,
		index_size_bytes: 14820412,
		last_crawl_at: '2026-11-05 09:15:30',
		search_count: 87
	});

	async function loadInitialStats() {
		try {
			stats = await api.getStats();
		} catch (err) {
			console.warn('Failed to load initial stats:', err);
		}
	}

	async function handleSearch(query: string, mode: SearchMode, filter?: SearchFilter) {
		currentQuery = query;
		currentMode = mode;
		currentCategory = filter?.category ?? 'general';
		const cur = tabs.find((t) => t.id === activeTabId);
		if (cur) {
			cur.query = query;
			cur.title = query;
			cur.page = 'results';
		}
		isSearching = true;
		searchResults = [];
		try {
			const resp = await api.search(query, mode, filter);
			searchResults = resp.documents;
			searchDurationMs = resp.duration_ms;
			searchTotal = resp.total;
			searchModeUsed = resp.mode ?? mode;
			searchFallback = resp.fallback ?? null;
		} catch (err) {
			console.error('Search failed:', err);
		} finally {
			isSearching = false;
		}
	}

	function handleNewTab() {
		const newId = 'tab-' + Date.now();
		tabs = [...tabs, { id: newId, title: 'Start Page', page: 'search', query: '' }];
		activeTabId = newId;
		currentQuery = '';
	}

	function handleSelectTab(id: string) {
		activeTabId = id;
		const t = tabs.find((x) => x.id === id);
		if (t) {
			currentQuery = t.query;
			if (t.settingsSection) {
				settingsSection = t.settingsSection;
			}
		}
	}

	function handleCloseTab(id: string) {
		clearAppliedNavSeq(id);
		api.webtabClose(id);

		if (tabs.length === 1) {
			tabs[0].title = 'Start Page';
			tabs[0].page = 'search';
			tabs[0].query = '';
			tabs[0].url = undefined;
			tabs[0].isLoadingWeb = false;
			currentQuery = '';
			return;
		}
		const index = tabs.findIndex((t) => t.id === id);
		const wasActive = activeTabId === id;
		tabs = tabs.filter((t) => t.id !== id);
		if (wasActive) {
			const nextTab = tabs[Math.max(0, index - 1)];
			activeTabId = nextTab.id;
			currentQuery = nextTab.query;
		}
	}

	function handleOpenSettings(section: 'general' | 'library' | 'sources' = 'general') {
		settingsSection = section;
		const cur = tabs.find((t) => t.id === activeTabId);
		if (cur) {
			cur.page = 'settings';
			cur.title = section === 'sources' ? 'Sources' : section === 'library' ? 'Library' : 'Settings';
			cur.settingsSection = section;
		}
	}

	function handleSidebarSelectPage(page: 'search' | 'library' | 'sources' | 'settings') {
		if (page === 'search') {
			const cur = tabs.find((t) => t.id === activeTabId);
			if (cur) {
				clearAppliedNavSeq(cur.id);
				api.webtabClose(cur.id);
				cur.page = 'search';
				cur.title = 'Start Page';
				cur.query = '';
				cur.url = undefined;
				cur.isLoadingWeb = false;
				currentQuery = '';
			}
		} else {
			handleOpenSettings(page === 'settings' ? 'general' : page);
		}
	}

	function handleOpenUrl(url: string, title?: string) {
		const seq = ++nextNavSeq;
		const cur = tabs.find((t) => t.id === activeTabId);
		if (cur) {
			if (cur.page === 'results' || cur.page === 'search') {
				cur.returnPage = cur.page;
				cur.returnQuery = cur.query;
			}
			cur.page = 'web';
			cur.url = url;
			cur.title = title || url;
			cur.query = url;
			cur.isLoadingWeb = true;
			cur.navSeq = seq;
			currentQuery = url;
		} else {
			const newId = 'tab-' + Date.now();
			tabs = [
				...tabs,
				{
					id: newId,
					title: title || url,
					page: 'web',
					query: url,
					url,
					isLoadingWeb: true,
					navSeq: seq
				}
			];
			activeTabId = newId;
			currentQuery = url;
		}
	}

	function handleOpenUrlInNewTab(url: string, title?: string) {
		const seq = ++nextNavSeq;
		const newId = 'tab-' + Date.now();
		let hostTitle = title || url;
		if (!title) {
			try {
				hostTitle = new URL(url).hostname.replace(/^www\./, '');
			} catch {
				hostTitle = url;
			}
		}
		tabs = [
			...tabs,
			{
				id: newId,
				title: hostTitle,
				page: 'web',
				query: url,
				url,
				returnPage: activeTab.page === 'results' ? 'results' : 'search',
				returnQuery: activeTab.page === 'results' ? activeTab.query : '',
				isLoadingWeb: true,
				navSeq: seq
			}
		];
		activeTabId = newId;
		currentQuery = url;
	}

	function handleExitWebTab() {
		const cur = tabs.find((t) => t.id === activeTabId);
		if (!cur) return;
		clearAppliedNavSeq(cur.id);
		api.webtabClose(cur.id);
		const targetPage = cur.returnPage === 'results' && searchResults.length > 0 ? 'results' : 'search';
		const restoredQuery = targetPage === 'results' ? (cur.returnQuery ?? '') : '';
		cur.page = targetPage;
		cur.url = undefined;
		cur.isLoadingWeb = false;
		cur.query = restoredQuery;
		cur.title = targetPage === 'results' && restoredQuery ? restoredQuery : 'Start Page';
		currentQuery = restoredQuery;
	}

	function handleCommandNavigate(screen: 'search' | 'library' | 'sources' | 'settings') {
		handleSidebarSelectPage(screen);
	}

	function toggleTheme() {
		theme = theme === 'dark' ? 'light' : 'dark';
		document.documentElement.setAttribute('data-theme', theme);
	}

	async function handleExport() {
		try {
			const fn = await api.exportLibrary();
			alert(`Library exported successfully: ${fn}`);
		} catch (e) {
			console.warn('Export failed:', e);
		}
	}

	// Ensure native child webviews are always hidden whenever active screen is not 'web'
	$effect(() => {
		if (activeTab.page !== 'web') {
			api.webtabHideAll();
		}
	});

	onMount(() => {
		loadInitialStats();
		document.documentElement.setAttribute('data-theme', theme);

		let unlistenLoad: (() => void) | null = null;
		let unlistenTitle: (() => void) | null = null;
		let unlistenPopup: (() => void) | null = null;

		if (api.isTauri()) {
			import('@tauri-apps/api/event')
				.then(async ({ listen }) => {
					unlistenLoad = await listen<{ tab_id: string; url: string; loading: boolean }>(
						'webtab-page-load',
						(event) => {
							const { tab_id, url, loading } = event.payload;
							const t = tabs.find((item) => item.id === tab_id);
							if (!t) return;
							t.isLoadingWeb = loading;
							if (url && (url.startsWith('http://') || url.startsWith('https://'))) {
								t.url = url;
								if (t.page === 'web') {
									t.query = url;
									if (t.id === activeTabId) {
										currentQuery = url;
									}
								}
							}
						}
					);

					unlistenTitle = await listen<{
						tab_id: string;
						title: string;
						url?: string | null;
					}>('webtab-title-changed', (event) => {
						const { tab_id, title, url } = event.payload;
						const t = tabs.find((item) => item.id === tab_id);
						if (!t) return;
						if (title && title.trim().length > 0 && t.page === 'web') {
							t.title = title.trim();
						}
						if (url && (url.startsWith('http://') || url.startsWith('https://'))) {
							t.url = url;
							if (t.page === 'web') {
								t.query = url;
								if (t.id === activeTabId) {
									currentQuery = url;
								}
							}
						}
					});

					unlistenPopup = await listen<{ url: string }>('webtab-new-window', (event) => {
						if (event.payload?.url) {
							handleOpenUrlInNewTab(event.payload.url);
						}
					});
				})
				.catch((err) => console.warn('Failed to attach webtab event listeners:', err));
		}

		return () => {
			unlistenLoad?.();
			unlistenTitle?.();
			unlistenPopup?.();
		};
	});
</script>

<div
	class="relative flex h-screen w-screen overflow-hidden bg-[var(--bg)] text-[var(--text)] transition-colors duration-200 select-none"
>
	<!-- Dynamic Ambient Wallpaper System (6 Curated Multi-Stop Gradients + Dim/Blur) -->
	<Wallpaper
		{wallpaper}
		{theme}
		dim={wallpaperDim}
		blur={wallpaperBlur}
	/>

	<!-- Left Column: Slim Modern Browser Sidebar (64px collapsed / 264px expanded) -->
	<Sidebar
		{tabs}
		{activeTabId}
		activePage={activeTab.page}
		onSelectPage={handleSidebarSelectPage}
		onSelectTab={handleSelectTab}
		onCloseTab={handleCloseTab}
		onNewTab={handleNewTab}
		onOpenUrl={handleOpenUrl}
	/>

	<!-- Right Column: Browser Chrome (TopBar + NavBar) & Seamless Content Area -->
	<div class="relative z-10 flex flex-1 flex-col h-screen min-w-0 overflow-hidden">
		<!-- Top Bar: Pill Tabs + New Tab + Command Search + Window Controls -->
		<TopBar
			{tabs}
			{activeTabId}
			onSelectTab={handleSelectTab}
			onCloseTab={handleCloseTab}
			onNewTab={handleNewTab}
			onOpenCommandPalette={() => (isCommandPaletteOpen = true)}
		/>

		<!-- Nav Bar: Navigation Buttons, VPN Badge, Search Field, Tools & Hamburger Menu -->
		<Navbar
			bind:tabs
			bind:activeTabId
			bind:query={currentQuery}
			bind:isOverlayOpen={isNavbarOverlayOpen}
			mode={currentMode}
			isLoading={isSearching || Boolean(activeTab.page === 'web' && activeTab.isLoadingWeb)}
			onSearch={handleSearch}
			onOpenUrl={handleOpenUrl}
			onNewTab={handleNewTab}
			onOpenSettings={handleOpenSettings}
			bind:theme
		/>

		<!-- Main Content Area: Seamless over wallpaper without enclosing card -->
		<main class="relative flex-1 min-h-0 overflow-y-auto overflow-x-hidden no-scrollbar">
			{#key activeTab.id + '-' + activeTab.page}
				<div
					class={activeTab.page === 'web'
						? 'min-h-full'
						: activeTab.page === 'search'
							? 'screen-wipe h-full min-h-full'
							: 'screen-wipe min-h-full'}
				>
					{#if activeTab.page === 'search'}
						<StartPage
							onSearch={handleSearch}
							onOpenUrl={handleOpenUrl}
							{stats}
							{theme}
						/>
					{:else if activeTab.page === 'results'}
						<ResultsScreen
							results={searchResults}
							query={currentQuery}
							mode={currentMode}
							category={currentCategory}
							modeUsed={searchModeUsed}
							fallbackMessage={searchFallback}
							durationMs={searchDurationMs}
							totalCount={searchTotal}
							isLoading={isSearching}
							onSearchAgain={handleSearch}
							onOpenWebTab={handleOpenUrl}
							onBackToHome={() => handleSidebarSelectPage('search')}
						/>
					{:else if activeTab.page === 'settings'}
						<SettingsScreen
							bind:theme
							bind:activeSection={settingsSection}
							bind:wallpaper
							bind:wallpaperDim
							bind:wallpaperBlur
							bind:reduceTransparency
							onManualAdd={() => (isManualModalOpen = true)}
						/>
					{:else if activeTab.page === 'web' && activeTab.url}
						<WebTabScreen
							tabId={activeTab.id}
							url={activeTab.url}
							title={activeTab.title}
							isLoading={Boolean(activeTab.isLoadingWeb)}
							navSeq={activeTab.navSeq ?? 0}
							occluded={isAnyOverlayOpen}
							onClose={handleExitWebTab}
						/>
					{/if}
				</div>
			{/key}
		</main>
	</div>

	<!-- Command Palette Modal (Ctrl+K or TopBar Search) -->
	<CommandPalette
		bind:isOpen={isCommandPaletteOpen}
		onNavigate={handleCommandNavigate}
		onToggleTheme={toggleTheme}
		onAddSource={() => (isManualModalOpen = true)}
		onExport={handleExport}
		onSearch={(q) => handleSearch(q, currentMode)}
		{theme}
	/>

	<!-- Manual Document Entry Modal -->
	<ManualDocModal
		bind:isOpen={isManualModalOpen}
		onAdded={() => {
			loadInitialStats();
			settingsSection = 'library';
		}}
	/>
</div>

<style>
	/* Subtle and fast content wipe (180ms ease-out) */
	@keyframes softWipe {
		0% {
			opacity: 0;
			transform: translateY(6px);
		}
		100% {
			opacity: 1;
			transform: translateY(0);
		}
	}

	.screen-wipe {
		animation: softWipe 180ms cubic-bezier(0.16, 1, 0.3, 1) forwards;
	}
</style>
