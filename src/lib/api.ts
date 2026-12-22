import type {
	SearchMode,
	SearchFilter,
	SearchResponse,
	Source,
	DocumentItem,
	CrawlProgressEvent,
	AppStats,
	SettingsState,
	AiStatus
} from './types';

function isTauri(): boolean {
	return (
		typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
	);
}

async function invokeTauri<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
	if (isTauri()) {
		try {
			const { invoke } = await import('@tauri-apps/api/core');
			return await invoke<T>(cmd, args);
		} catch (err) {
			console.warn(`[Tauri IPC] ${cmd} failed, falling back to mock:`, err);
			throw err;
		}
	}
	throw new Error('Not running inside Tauri');
}

// Zero fake/dummy documents
const MOCK_DOCS: DocumentItem[] = [];

const MOCK_SOURCES: Source[] = [
	{
		id: 1,
		kind: 'web',
		uri: 'https://artcraft.com',
		label: 'ArtCraft & Editorial Tech',
		crawl_depth: 2,
		refresh_hours: 168,
		enabled: true,
		last_run_at: '2026-11-04 14:22:01',
		doc_count: 184
	},
	{
		id: 2,
		kind: 'folder',
		uri: 'C:/Users/jathniel/Documents/Research',
		label: 'Local Research Vault',
		crawl_depth: 3,
		refresh_hours: 24,
		enabled: true,
		last_run_at: '2026-11-05 09:15:30',
		doc_count: 842
	},
	{
		id: 3,
		kind: 'bookmark',
		uri: 'C:/Users/jathniel/Bookmarks/browser_export.html',
		label: 'Chrome & Edge Bookmarks',
		crawl_depth: 1,
		refresh_hours: 720,
		enabled: true,
		last_run_at: '2026-11-02 11:00:44',
		doc_count: 619
	},
	{
		id: 4,
		kind: 'web',
		uri: 'https://docs.rs/tantivy',
		label: 'Rust Tantivy Documentation',
		crawl_depth: 2,
		refresh_hours: 336,
		enabled: true,
		last_run_at: '2026-11-01 19:30:00',
		doc_count: 340
	}
];

let mockDocs = [...MOCK_DOCS];
let mockSources = [...MOCK_SOURCES];

export const api = {
	async search(
		query: string,
		mode: SearchMode = 'hybrid',
		filter?: SearchFilter
	): Promise<SearchResponse> {
		try {
			return await invokeTauri<SearchResponse>('search', { query, mode, filter });
		} catch {
			const q = query.trim();
			const start = performance.now();
			if (!q) {
				return { documents: [], total: 0, duration_ms: 0, query };
			}
			const stripHtml = (html: string) => html.replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ').trim();

			try {
				if (filter?.category === 'images') {
					const fetchCommons = async (term: string): Promise<DocumentItem[]> => {
						const r = await fetch(
							`https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrsearch=${encodeURIComponent(term)}&gsrnamespace=6&gsrlimit=24&prop=imageinfo&iiprop=url&iiurlwidth=640&format=json&origin=*`
						);
						if (!r.ok) return [];
						const data = await r.json();
						const pages = data?.query?.pages ? Object.values(data.query.pages) : [];
						return (pages as Array<Record<string, any>>)
							.map((p, idx) => {
								const info = p?.imageinfo?.[0];
								const thumb = info?.thumburl || info?.url;
								const pageUrl = info?.descriptionurl || info?.url;
								if (!thumb || !pageUrl) return null;
								const rawTitle = String(p?.title || '').replace(/^File:/, '');
								const cleanTitle = rawTitle.replace(/\.[^.]+$/, '').replace(/_/g, ' ');
								return {
									id: idx + 1,
									source_id: 0,
									url: pageUrl,
									title: cleanTitle,
									description: '',
									content_hash: '',
									lang: 'en',
									word_count: 0,
									fetched_at: new Date().toISOString(),
									pinned: false,
									tags: ['Images', 'Wikimedia Commons'],
									score: 1 / (idx + 1),
									source_kind: 'web',
									source_label: 'commons.wikimedia.org',
									thumbnail: thumb,
									img_src: thumb,
									engine: 'Wikimedia Commons'
								} as DocumentItem;
							})
							.filter((x): x is DocumentItem => x !== null);
					};

					let imgs = await fetchCommons(q);
					if (imgs.length === 0) {
						const sr = await fetch(
							`https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch=${encodeURIComponent(q)}&srlimit=1&utf8=1&format=json&origin=*`
						);
						if (sr.ok) {
							const sj = await sr.json();
							const sugg = sj?.query?.searchinfo?.suggestion;
							if (sugg) imgs = await fetchCommons(sugg);
						}
					}
					return {
						documents: imgs,
						total: imgs.length,
						duration_ms: Math.round(performance.now() - start),
						query,
						mode
					};
				}

				const fetchWikiSearch = async (term: string) => {
					const resp = await fetch(
						`https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch=${encodeURIComponent(term)}&srlimit=12&utf8=1&format=json&origin=*`
					);
					if (!resp.ok) return { docs: [] as DocumentItem[], suggestion: null as string | null };
					const data = await resp.json();
					const items: Array<Record<string, any>> = data?.query?.search || [];
					const suggestion: string | null = data?.query?.searchinfo?.suggestion || null;
					const docs: DocumentItem[] = items.map((it, idx) => {
						const title = String(it.title || '');
						const cleanSnippet = stripHtml(String(it.snippet || ''));
						const url = `https://en.wikipedia.org/wiki/${encodeURIComponent(title.replace(/ /g, '_'))}`;
						return {
							id: idx + 1,
							source_id: 0,
							url,
							title,
							description: cleanSnippet || title,
							content_hash: '',
							lang: 'en',
							word_count: Number(it.wordcount || 300),
							fetched_at: new Date().toISOString(),
							pinned: false,
							tags: ['Web', 'Wikipedia'],
							snippet: cleanSnippet || undefined,
							score: 1 / (idx + 1),
							source_kind: 'web',
							source_label: 'en.wikipedia.org',
							engine: 'Wikipedia'
						};
					});
					return { docs, suggestion };
				};

				let { docs, suggestion } = await fetchWikiSearch(q);
				if (docs.length === 0 && suggestion) {
					const retry = await fetchWikiSearch(suggestion);
					docs = retry.docs;
				}
				if (docs.length > 0) {
					return {
						documents: docs,
						total: docs.length,
						duration_ms: Math.round(performance.now() - start),
						query,
						mode
					};
				}
			} catch (fetchErr) {
				console.warn('Browser fallback search failed:', fetchErr);
			}

			return {
				documents: [],
				total: 0,
				duration_ms: Math.round(performance.now() - start),
				query,
				mode
			};
		}
	},

	async suggest(prefix: string): Promise<string[]> {
		try {
			return await invokeTauri<string[]>('suggest', { prefix });
		} catch {
			if (!prefix.trim())
				return [
					'Local-First Software',
					'Tantivy Search Engine',
					'ArtCraft UI',
					'Reciprocal Rank Fusion'
				];
			const p = prefix.toLowerCase();
			const suggestions = new Set<string>();
			mockDocs.forEach((d) => {
				if (d.title.toLowerCase().includes(p)) suggestions.add(d.title);
				d.tags.forEach((t) => {
					if (t.toLowerCase().includes(p)) suggestions.add(`tag:${t}`);
				});
			});
			return Array.from(suggestions).slice(0, 6);
		}
	},

	async getSources(): Promise<Source[]> {
		try {
			return await invokeTauri<Source[]>('get_sources');
		} catch {
			return mockSources;
		}
	},

	async addSource(source: Omit<Source, 'id' | 'last_run_at' | 'doc_count'>): Promise<Source> {
		try {
			return await invokeTauri<Source>('add_source', { source });
		} catch {
			const newSource: Source = {
				...source,
				id: Date.now(),
				last_run_at: null,
				doc_count: 0
			};
			mockSources = [newSource, ...mockSources];
			return newSource;
		}
	},

	async deleteSource(id: number): Promise<void> {
		try {
			await invokeTauri<void>('delete_source', { id });
		} catch {
			mockSources = mockSources.filter((s) => s.id !== id);
		}
	},

	async toggleSource(id: number, enabled: boolean): Promise<void> {
		try {
			await invokeTauri<void>('toggle_source', { id, enabled });
		} catch {
			mockSources = mockSources.map((s) => (s.id === id ? { ...s, enabled } : s));
		}
	},

	async crawlNow(sourceId: number): Promise<void> {
		try {
			await invokeTauri<void>('crawl_now', { sourceId });
		} catch {
			console.log(`[Mock Crawl] Triggered crawl for source ${sourceId}`);
		}
	},

	async openDocument(urlOrPath: string): Promise<void> {
		try {
			await invokeTauri<void>('open_document', { url: urlOrPath });
		} catch {
			if (urlOrPath.startsWith('http://') || urlOrPath.startsWith('https://')) {
				window.open(urlOrPath, '_blank');
			} else {
				alert(`Opening local document: ${urlOrPath}`);
			}
		}
	},

	async pinDocument(id: number, pinned: boolean): Promise<void> {
		try {
			await invokeTauri<void>('pin_document', { id, pinned });
		} catch {
			mockDocs = mockDocs.map((d) => (d.id === id ? { ...d, pinned } : d));
		}
	},

	async tagDocument(id: number, tags: string[]): Promise<void> {
		try {
			await invokeTauri<void>('tag_document', { id, tags });
		} catch {
			mockDocs = mockDocs.map((d) => (d.id === id ? { ...d, tags } : d));
		}
	},

	async getStats(): Promise<AppStats> {
		try {
			return await invokeTauri<AppStats>('get_stats');
		} catch {
			const totalDocs =
				mockSources.reduce((acc, s) => acc + (s.doc_count || 0), 0) || mockDocs.length;
			return {
				total_documents: totalDocs,
				total_sources: mockSources.length,
				index_size_bytes: 14820412,
				last_crawl_at: '2026-11-05 09:15:30',
				search_count: 87
			};
		}
	},

	async exportLibrary(): Promise<string> {
		try {
			return await invokeTauri<string>('export_library');
		} catch {
			return 'library_backup_20261105.zip';
		}
	},

	async importLibrary(filePath: string): Promise<{ restored_docs: number }> {
		try {
			return await invokeTauri<{ restored_docs: number }>('import_library', { filePath });
		} catch {
			return { restored_docs: mockDocs.length };
		}
	},

	async addManualDocument(doc: {
		url: string;
		title: string;
		body: string;
		tags: string[];
	}): Promise<DocumentItem> {
		try {
			return await invokeTauri<DocumentItem>('add_manual_document', { doc });
		} catch {
			const newDoc: DocumentItem = {
				id: Date.now(),
				source_id: 1,
				url: doc.url,
				title: doc.title,
				description: doc.body.slice(0, 140) + '...',
				content_hash: 'manual_' + Date.now().toString(16),
				lang: 'en',
				word_count: doc.body.split(/\s+/).length,
				fetched_at: new Date().toISOString().replace('T', ' ').slice(0, 19),
				pinned: false,
				tags: doc.tags,
				snippet: doc.body.slice(0, 200),
				score: 1.0,
				source_kind: 'web',
				source_label: 'Manual Entry'
			};
			mockDocs = [newDoc, ...mockDocs];
			return newDoc;
		}
	},

	async checkAiStatus(): Promise<AiStatus> {
		try {
			return await invokeTauri<AiStatus>('check_ai_status');
		} catch {
			return {
				ollama_available: false,
				ollama_url: 'http://localhost:11434',
				embedding_model: 'nomic-embed-text',
				available_models: [],
				searxng_available: false,
				searxng_url: 'http://localhost:8888'
			};
		}
	},

	async saveSettings(settings: Record<string, string>): Promise<void> {
		try {
			await invokeTauri<void>('save_settings', { settings });
		} catch {
			// Mock local storage fallback
			if (typeof localStorage !== 'undefined') {
				Object.entries(settings).forEach(([k, v]) => localStorage.setItem(`qori_setting_${k}`, v));
			}
		}
	},

	async getSettings(): Promise<Record<string, string>> {
		try {
			return await invokeTauri<Record<string, string>>('get_settings');
		} catch {
			return {};
		}
	},

	isTauri(): boolean {
		return isTauri();
	},

	async webtabOpen(params: {
		tabId: string;
		url: string;
		x: number;
		y: number;
		width: number;
		height: number;
		navigateIfExists: boolean;
		visible: boolean;
	}): Promise<{ label: string; current_url: string } | null> {
		if (!isTauri()) return null;
		try {
			return await invokeTauri<{ label: string; current_url: string }>('webtab_open', params);
		} catch (err) {
			console.error('[webtab_open] failed:', err);
			return null;
		}
	},

	async webtabNavigate(tabId: string, url: string): Promise<void> {
		if (!isTauri()) return;
		try {
			await invokeTauri<void>('webtab_navigate', { tabId, url });
		} catch (err) {
			console.warn('[webtab_navigate] failed:', err);
		}
	},

	async webtabSetBounds(
		tabId: string,
		x: number,
		y: number,
		width: number,
		height: number
	): Promise<void> {
		if (!isTauri()) return;
		try {
			await invokeTauri<void>('webtab_set_bounds', { tabId, x, y, width, height });
		} catch (err) {
			console.warn('[webtab_set_bounds] failed:', err);
		}
	},

	async webtabSetVisible(tabId: string, visible: boolean): Promise<void> {
		if (!isTauri()) return;
		try {
			await invokeTauri<void>('webtab_set_visible', { tabId, visible });
		} catch (err) {
			console.warn('[webtab_set_visible] failed:', err);
		}
	},

	async webtabHideAll(): Promise<void> {
		if (!isTauri()) return;
		try {
			await invokeTauri<void>('webtab_hide_all');
		} catch (err) {
			console.warn('[webtab_hide_all] failed:', err);
		}
	},

	async webtabClose(tabId: string): Promise<void> {
		if (!isTauri()) return;
		try {
			await invokeTauri<void>('webtab_close', { tabId });
		} catch (err) {
			console.warn('[webtab_close] failed:', err);
		}
	},

	async webtabAction(tabId: string, action: 'reload' | 'back' | 'forward'): Promise<void> {
		if (!isTauri()) return;
		try {
			await invokeTauri<void>('webtab_action', { tabId, action });
		} catch (err) {
			console.warn('[webtab_action] failed:', err);
		}
	}
};
