use std::collections::{HashMap, HashSet};
use tantivy::query::{AllQuery, BooleanQuery, Occur, PhraseQuery, Query, RegexQuery, TermQuery};
use tantivy::schema::{IndexRecordOption, Term};

#[derive(Debug, Default, PartialEq, Clone)]
pub struct ParsedQueryCriteria {
    pub phrases: Vec<String>,
    pub terms: Vec<String>,
    pub excludes: Vec<String>,
    pub site: Option<String>,
    pub tag: Option<String>,
    pub before_date: Option<String>,
    pub after_date: Option<String>,
}

pub fn parse_search_syntax(input: &str) -> ParsedQueryCriteria {
    let mut criteria = ParsedQueryCriteria::default();
    let mut chars = input.chars().peekable();
    let mut current_token = String::new();

    while let Some(&ch) = chars.peek() {
        if ch == '"' {
            chars.next(); // consume opening quote
            let mut phrase = String::new();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                phrase.push(c);
            }
            if !phrase.trim().is_empty() {
                criteria.phrases.push(phrase.trim().to_lowercase());
            }
        } else if ch.is_whitespace() {
            chars.next();
            if !current_token.is_empty() {
                process_token(std::mem::take(&mut current_token), &mut criteria);
            }
        } else {
            current_token.push(ch);
            chars.next();
        }
    }

    if !current_token.is_empty() {
        process_token(current_token, &mut criteria);
    }

    criteria
}

fn process_token(token: String, criteria: &mut ParsedQueryCriteria) {
    let lower = token.to_lowercase();
    if let Some(stripped) = lower.strip_prefix('-') {
        if !stripped.is_empty() {
            criteria.excludes.push(stripped.to_string());
        }
    } else if let Some(stripped) = lower.strip_prefix("site:") {
        if !stripped.is_empty() {
            criteria.site = Some(stripped.to_string());
        }
    } else if let Some(stripped) = lower.strip_prefix("tag:") {
        if !stripped.is_empty() {
            criteria.tag = Some(stripped.to_string());
        }
    } else if let Some(stripped) = lower.strip_prefix("before:") {
        if !stripped.is_empty() {
            criteria.before_date = Some(stripped.to_string());
        }
    } else if let Some(stripped) = lower.strip_prefix("after:") {
        if !stripped.is_empty() {
            criteria.after_date = Some(stripped.to_string());
        }
    } else if !token.trim().is_empty() {
        criteria.terms.push(lower);
    }
}

pub fn build_tantivy_query(
    criteria: &ParsedQueryCriteria,
    fields: &crate::indexer::TantivyFields,
) -> Box<dyn Query> {
    let mut clauses: Vec<(Occur, Box<dyn Query>)> = Vec::new();

    // 1. Exact Phrases (PhraseQuery across title, body)
    for phrase in &criteria.phrases {
        let words: Vec<&str> = phrase.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }

        let body_terms: Vec<Term> = words
            .iter()
            .map(|w| Term::from_field_text(fields.body, w))
            .collect();
        let title_terms: Vec<Term> = words
            .iter()
            .map(|w| Term::from_field_text(fields.title, w))
            .collect();

        let phrase_body = PhraseQuery::new(body_terms);
        let phrase_title = PhraseQuery::new(title_terms);

        let sub_bool = BooleanQuery::new(vec![
            (Occur::Should, Box::new(phrase_body)),
            (Occur::Should, Box::new(phrase_title)),
        ]);
        clauses.push((Occur::Must, Box::new(sub_bool)));
    }

    // 2. Normal Terms (Must match in either title, body, or tags)
    for term in &criteria.terms {
        let title_term = Term::from_field_text(fields.title, term);
        let body_term = Term::from_field_text(fields.body, term);
        let tags_term = Term::from_field_text(fields.tags, term);

        let mut sub_clauses: Vec<(Occur, Box<dyn Query>)> = vec![
            (
                Occur::Should,
                Box::new(TermQuery::new(
                    title_term.clone(),
                    IndexRecordOption::WithFreqsAndPositions,
                )),
            ),
            (
                Occur::Should,
                Box::new(TermQuery::new(
                    body_term.clone(),
                    IndexRecordOption::WithFreqsAndPositions,
                )),
            ),
            (
                Occur::Should,
                Box::new(TermQuery::new(
                    tags_term.clone(),
                    IndexRecordOption::WithFreqsAndPositions,
                )),
            ),
        ];

        // Also match as regex prefix for short queries like "da" -> "database", "data"
        if term.len() >= 2 {
            let pattern = format!("{}.*", regex::escape(term));
            if let Ok(rq) = RegexQuery::from_pattern(&pattern, fields.title) {
                sub_clauses.push((Occur::Should, Box::new(rq)));
            }
            if let Ok(rq) = RegexQuery::from_pattern(&pattern, fields.body) {
                sub_clauses.push((Occur::Should, Box::new(rq)));
            }
            if let Ok(rq) = RegexQuery::from_pattern(&pattern, fields.tags) {
                sub_clauses.push((Occur::Should, Box::new(rq)));
            }
        }

        clauses.push((Occur::Must, Box::new(BooleanQuery::new(sub_clauses))));
    }

    // 3. Excludes (Occur::MustNot)
    for excl in &criteria.excludes {
        let title_term = Term::from_field_text(fields.title, excl);
        let body_term = Term::from_field_text(fields.body, excl);

        clauses.push((
            Occur::MustNot,
            Box::new(TermQuery::new(title_term, IndexRecordOption::Basic)),
        ));
        clauses.push((
            Occur::MustNot,
            Box::new(TermQuery::new(body_term, IndexRecordOption::Basic)),
        ));
    }

    // 4. Site filter
    if let Some(ref site) = criteria.site {
        let domain_term = Term::from_field_text(fields.domain, site);
        clauses.push((
            Occur::Must,
            Box::new(TermQuery::new(domain_term, IndexRecordOption::Basic)),
        ));
    }

    // 5. Tag filter
    if let Some(ref tag) = criteria.tag {
        let tag_term = Term::from_field_text(fields.tags, tag);
        clauses.push((
            Occur::Must,
            Box::new(TermQuery::new(tag_term, IndexRecordOption::Basic)),
        ));
    }

    if clauses.is_empty() {
        Box::new(AllQuery)
    } else {
        Box::new(BooleanQuery::new(clauses))
    }
}

fn snap_char_floor(s: &str, mut idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

pub fn highlight_snippets(text: &str, query_terms: &[String], max_len: usize) -> String {
    if text.is_empty() {
        return String::new();
    }

    let mut best_start = 0;

    // Case-insensitive search directly against original UTF-8 byte positions
    for term in query_terms {
        if term.len() < 2 {
            continue;
        }
        let pattern = format!("(?i){}", regex::escape(term));
        if let Ok(re) = regex::Regex::new(&pattern) {
            if let Some(m) = re.find(text) {
                best_start = snap_char_floor(text, m.start().saturating_sub(60));
                break;
            }
        }
    }

    let end_index = snap_char_floor(text, (best_start + max_len).min(text.len()));
    let slice = &text[best_start..end_index];

    let mut result = slice.to_string();
    for term in query_terms {
        if term.len() < 2 {
            continue;
        }
        let re_pattern = format!("(?i)({})", regex::escape(term));
        if let Ok(re) = regex::Regex::new(&re_pattern) {
            result = re.replace_all(&result, "<mark>$1</mark>").to_string();
        }
    }

    if best_start > 0 {
        format!("...{}...", result.trim())
    } else if end_index < text.len() {
        format!("{}...", result.trim())
    } else {
        result
    }
}

/// Reciprocal Rank Fusion (RRF) for blending BM25 ranks with vector semantic ranks.
/// Formula: RRF_score(d) = sum(1.0 / (k + rank_i))
pub fn reciprocal_rank_fusion(
    bm25_ranked_ids: &[i64],
    vector_ranked_ids: &[i64],
    k: f32,
) -> Vec<(i64, f32)> {
    let mut scores: HashMap<i64, f32> = HashMap::new();

    for (rank, &id) in bm25_ranked_ids.iter().enumerate() {
        let rrf = 1.0 / (k + (rank as f32 + 1.0));
        *scores.entry(id).or_insert(0.0) += rrf;
    }

    for (rank, &id) in vector_ranked_ids.iter().enumerate() {
        let rrf = 1.0 / (k + (rank as f32 + 1.0));
        *scores.entry(id).or_insert(0.0) += rrf;
    }

    let mut fused: Vec<(i64, f32)> = scores.into_iter().collect();
    fused.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    fused
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn decode_yahoo_redirect_url(raw_href: &str) -> String {
    if let Some(pos) = raw_href.find("/RU=") {
        let rest = &raw_href[pos + 4..];
        let encoded_url = rest.split('/').next().unwrap_or(rest);
        let decoded = percent_decode(encoded_url);
        if decoded.starts_with("http://") || decoded.starts_with("https://") {
            return decoded;
        }
    }
    raw_href.to_string()
}

fn is_yahoo_internal_host(host: &str) -> bool {
    let h = host.to_lowercase();
    h == "yahoo.com" || h.ends_with(".yahoo.com")
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_html_tags(raw: &str) -> String {
    let frag = scraper::Html::parse_fragment(raw);
    collapse_whitespace(&frag.root_element().text().collect::<String>())
}

fn parse_yahoo_results(html: &str, query_terms: &[String]) -> Vec<crate::store::DocumentRecord> {
    let document = scraper::Html::parse_document(html);
    let algo_sel = match scraper::Selector::parse("div.algo") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let title_a_sel = match scraper::Selector::parse(".compTitle a[href]") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let h3_sel = scraper::Selector::parse("h3").ok();
    let crumb_sel = scraper::Selector::parse("span.fc-obsidian, span.p-abs").ok();
    let snippet_sel = scraper::Selector::parse(".compText p, .compText").ok();
    let sitelink_sel = scraper::Selector::parse(".compList a[href]").ok();

    let mut results = Vec::new();
    let mut seen_urls = HashSet::new();

    for item in document.select(&algo_sel) {
        let a = match item.select(&title_a_sel).next() {
            Some(el) => el,
            None => continue,
        };

        let raw_href = match a.value().attr("href") {
            Some(h) if !h.is_empty() => h,
            _ => continue,
        };

        let real_url = decode_yahoo_redirect_url(raw_href);
        let parsed_url = match url::Url::parse(&real_url) {
            Ok(u) if u.scheme() == "http" || u.scheme() == "https" => u,
            _ => continue,
        };

        let domain = match parsed_url.host_str() {
            Some(h) if !is_yahoo_internal_host(h) => h.to_string(),
            _ => continue,
        };

        if !seen_urls.insert(real_url.clone()) {
            continue;
        }

        // Extract clean title without glued inline URL breadcrumbs
        let mut title = a
            .value()
            .attr("aria-label")
            .map(collapse_whitespace)
            .unwrap_or_default();

        if title.is_empty() {
            if let Some(ref h3_s) = h3_sel {
                if let Some(h3) = item.select(h3_s).next() {
                    let full_h3 = collapse_whitespace(&h3.text().collect::<String>());
                    let crumb = crumb_sel
                        .as_ref()
                        .and_then(|cs| h3.select(cs).next())
                        .map(|c| collapse_whitespace(&c.text().collect::<String>()))
                        .unwrap_or_default();
                    title = if !crumb.is_empty() && full_h3.starts_with(&crumb) {
                        full_h3[crumb.len()..].trim().to_string()
                    } else {
                        full_h3
                    };
                }
            }
        }

        if title.is_empty() {
            title = collapse_whitespace(&a.text().collect::<String>());
        }
        if title.is_empty() {
            continue;
        }

        let raw_snippet = snippet_sel
            .as_ref()
            .and_then(|ss| item.select(ss).next())
            .map(|p| collapse_whitespace(&p.text().collect::<String>()))
            .unwrap_or_default();

        let highlighted = if !raw_snippet.is_empty() {
            Some(highlight_snippets(&raw_snippet, query_terms, 240))
        } else {
            None
        };

        // Extract inline sitelinks if present
        let mut sub_pages = Vec::new();
        if let Some(ref sl_s) = sitelink_sel {
            for sa in item.select(sl_s) {
                if let Some(shref) = sa.value().attr("href") {
                    let surl = decode_yahoo_redirect_url(shref);
                    if let Ok(su) = url::Url::parse(&surl) {
                        if let Some(shost) = su.host_str() {
                            if !is_yahoo_internal_host(shost) && surl != real_url {
                                let stitle = collapse_whitespace(&sa.text().collect::<String>());
                                if !stitle.is_empty()
                                    && !sub_pages
                                        .iter()
                                        .any(|b: &crate::store::SubPageBranch| b.url == surl)
                                {
                                    sub_pages.push(crate::store::SubPageBranch {
                                        title: stitle,
                                        url: surl,
                                        snippet: None,
                                    });
                                    if sub_pages.len() >= 6 {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let idx = results.len();
        results.push(crate::store::DocumentRecord {
            id: (idx + 1) as i64,
            source_id: 0,
            url: real_url,
            title,
            description: raw_snippet.clone(),
            content_hash: String::new(),
            lang: "en".to_string(),
            word_count: raw_snippet.split_whitespace().count() as i64,
            fetched_at: chrono::Utc::now().to_rfc3339(),
            pinned: false,
            tags: vec!["Web".to_string(), domain.clone()],
            snippet: highlighted,
            score: Some(1.0 / (idx as f32 + 1.0)),
            source_kind: Some("web".to_string()),
            source_label: Some(domain),
            sub_pages,
            thumbnail: None,
            img_src: None,
            published_date: None,
            engine: Some("Yahoo".to_string()),
        });
    }

    results
}

fn parse_bing_videos(html: &str) -> Vec<crate::store::DocumentRecord> {
    let document = scraper::Html::parse_document(html);
    let vrhm_sel = match scraper::Selector::parse("[vrhm]") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };

    let mut results = Vec::new();
    let mut seen_urls = HashSet::new();

    for el in document.select(&vrhm_sel) {
        let vrhm_raw = match el.value().attr("vrhm") {
            Some(v) if !v.is_empty() => v,
            _ => continue,
        };

        let json: serde_json::Value = match serde_json::from_str(vrhm_raw) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let murl = json.get("murl").and_then(|v| v.as_str()).unwrap_or("");
        let pgurl = json.get("pgurl").and_then(|v| v.as_str()).unwrap_or("");
        let video_url = if murl.starts_with("http://") || murl.starts_with("https://") {
            murl.to_string()
        } else if pgurl.starts_with("http://") || pgurl.starts_with("https://") {
            pgurl.to_string()
        } else {
            continue;
        };

        if !seen_urls.insert(video_url.clone()) {
            continue;
        }

        let title = json
            .get("vt")
            .and_then(|v| v.as_str())
            .map(collapse_whitespace)
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }

        let thumb = json
            .get("smturl")
            .or_else(|| json.get("mmsturl"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());

        let duration = json.get("du").and_then(|v| v.as_str()).unwrap_or("");
        let channel = json
            .get("capt")
            .and_then(|c| c.get("crtnamemore"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let desc = match (!duration.is_empty(), !channel.is_empty()) {
            (true, true) => format!("Durasi {} · {}", duration, channel),
            (true, false) => format!("Durasi {}", duration),
            (false, true) => channel.to_string(),
            (false, false) => String::new(),
        };

        let domain = url::Url::parse(&video_url)
            .ok()
            .and_then(|u| u.host_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "Video".to_string());

        let idx = results.len();
        results.push(crate::store::DocumentRecord {
            id: (idx + 1) as i64,
            source_id: 0,
            url: video_url,
            title,
            description: desc.clone(),
            content_hash: String::new(),
            lang: "en".to_string(),
            word_count: desc.split_whitespace().count() as i64,
            fetched_at: chrono::Utc::now().to_rfc3339(),
            pinned: false,
            tags: vec!["Video".to_string(), domain.clone()],
            snippet: if desc.is_empty() { None } else { Some(desc) },
            score: Some(1.0 / (idx as f32 + 1.0)),
            source_kind: Some("web".to_string()),
            source_label: Some(domain),
            sub_pages: Vec::new(),
            thumbnail: thumb.clone(),
            img_src: thumb,
            published_date: if duration.is_empty() {
                None
            } else {
                Some(duration.to_string())
            },
            engine: Some("Videos".to_string()),
        });
    }

    results
}

fn parse_bing_news(html: &str, query_terms: &[String]) -> Vec<crate::store::DocumentRecord> {
    let document = scraper::Html::parse_document(html);
    let card_sel = match scraper::Selector::parse("div.news-card, div.newscard") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let title_sel = match scraper::Selector::parse("a.title[href]") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let snippet_sel = scraper::Selector::parse(".snippet").ok();
    let img_sel = scraper::Selector::parse("img").ok();

    let mut results = Vec::new();
    let mut seen_urls = HashSet::new();

    for card in document.select(&card_sel) {
        let a = match card.select(&title_sel).next() {
            Some(el) => el,
            None => continue,
        };
        let href = match a.value().attr("href") {
            Some(h) if h.starts_with("http://") || h.starts_with("https://") => h.to_string(),
            _ => continue,
        };
        if !seen_urls.insert(href.clone()) {
            continue;
        }

        let title = collapse_whitespace(&a.text().collect::<String>());
        if title.is_empty() {
            continue;
        }

        let raw_snippet = snippet_sel
            .as_ref()
            .and_then(|ss| card.select(ss).next())
            .map(|s| collapse_whitespace(&s.text().collect::<String>()))
            .unwrap_or_default();

        let thumb = img_sel
            .as_ref()
            .and_then(|is| card.select(is).next())
            .and_then(|img| img.value().attr("src").or_else(|| img.value().attr("data-src")))
            .map(|s| {
                if s.starts_with("//") {
                    format!("https:{}", s)
                } else {
                    s.to_string()
                }
            })
            .filter(|s| s.starts_with("http"));

        let domain = url::Url::parse(&href)
            .ok()
            .and_then(|u| u.host_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "News".to_string());

        let highlighted = if !raw_snippet.is_empty() {
            Some(highlight_snippets(&raw_snippet, query_terms, 240))
        } else {
            None
        };

        let idx = results.len();
        results.push(crate::store::DocumentRecord {
            id: (idx + 1) as i64,
            source_id: 0,
            url: href,
            title,
            description: raw_snippet.clone(),
            content_hash: String::new(),
            lang: "en".to_string(),
            word_count: raw_snippet.split_whitespace().count() as i64,
            fetched_at: chrono::Utc::now().to_rfc3339(),
            pinned: false,
            tags: vec!["News".to_string(), domain.clone()],
            snippet: highlighted,
            score: Some(1.0 / (idx as f32 + 1.0)),
            source_kind: Some("web".to_string()),
            source_label: Some(domain),
            sub_pages: Vec::new(),
            thumbnail: thumb.clone(),
            img_src: thumb,
            published_date: None,
            engine: Some("News".to_string()),
        });
    }

    results
}

async fn resolve_wikipedia_suggestion(api_client: &reqwest::Client, query: &str) -> Option<String> {
    let encoded = urlencoding_encode(query);
    let url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&srlimit=1&utf8=1&format=json",
        encoded
    );
    let resp = api_client.get(&url).send().await.ok()?;
    let json = resp.json::<serde_json::Value>().await.ok()?;
    json.get("query")?
        .get("searchinfo")?
        .get("suggestion")?
        .as_str()
        .map(|s| s.to_string())
}

async fn search_wikimedia_images(
    api_client: &reqwest::Client,
    query: &str,
) -> Vec<crate::store::DocumentRecord> {
    async fn fetch_commons(
        api_client: &reqwest::Client,
        q: &str,
    ) -> Vec<crate::store::DocumentRecord> {
        let encoded = urlencoding_encode(q);
        let url = format!(
            "https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrsearch={}&gsrnamespace=6&gsrlimit=24&prop=imageinfo&iiprop=url&iiurlwidth=640&format=json",
            encoded
        );
        let resp = match api_client.get(&url).send().await {
            Ok(r) if r.status().is_success() => r,
            _ => return Vec::new(),
        };
        let json = match resp.json::<serde_json::Value>().await {
            Ok(j) => j,
            Err(_) => return Vec::new(),
        };
        let pages = match json
            .get("query")
            .and_then(|q| q.get("pages"))
            .and_then(|p| p.as_object())
        {
            Some(p) => p,
            None => return Vec::new(),
        };

        let mut docs = Vec::new();
        for (_page_id, page_val) in pages {
            let raw_title = page_val
                .get("title")
                .and_then(|t| t.as_str())
                .unwrap_or_default();
            let clean_title = raw_title
                .strip_prefix("File:")
                .unwrap_or(raw_title)
                .rsplit_once('.')
                .map(|(stem, _)| stem)
                .unwrap_or(raw_title)
                .replace('_', " ");

            let info = page_val
                .get("imageinfo")
                .and_then(|arr| arr.as_array())
                .and_then(|arr| arr.first());

            if let Some(info) = info {
                let full_url = info.get("url").and_then(|u| u.as_str()).unwrap_or_default();
                let thumb_url = info
                    .get("thumburl")
                    .and_then(|u| u.as_str())
                    .unwrap_or(full_url);
                let desc_url = info
                    .get("descriptionurl")
                    .and_then(|u| u.as_str())
                    .unwrap_or(full_url);

                if !thumb_url.is_empty() && !desc_url.is_empty() {
                    let idx = docs.len();
                    docs.push(crate::store::DocumentRecord {
                        id: (idx + 1) as i64,
                        source_id: 0,
                        url: desc_url.to_string(),
                        title: clean_title,
                        description: String::new(),
                        content_hash: String::new(),
                        lang: "en".to_string(),
                        word_count: 0,
                        fetched_at: chrono::Utc::now().to_rfc3339(),
                        pinned: false,
                        tags: vec!["Images".to_string(), "Wikimedia Commons".to_string()],
                        snippet: None,
                        score: Some(1.0 / (idx as f32 + 1.0)),
                        source_kind: Some("web".to_string()),
                        source_label: Some("commons.wikimedia.org".to_string()),
                        sub_pages: Vec::new(),
                        thumbnail: Some(thumb_url.to_string()),
                        img_src: Some(thumb_url.to_string()),
                        published_date: None,
                        engine: Some("Wikimedia Commons".to_string()),
                    });
                }
            }
        }
        docs
    }

    let direct = fetch_commons(api_client, query).await;
    if !direct.is_empty() {
        return direct;
    }

    if let Some(suggestion) = resolve_wikipedia_suggestion(api_client, query).await {
        return fetch_commons(api_client, &suggestion).await;
    }

    Vec::new()
}

async fn search_wikipedia_fallback(
    api_client: &reqwest::Client,
    query: &str,
    query_terms: &[String],
) -> Vec<crate::store::DocumentRecord> {
    async fn fetch_wiki_list(
        api_client: &reqwest::Client,
        q: &str,
        query_terms: &[String],
    ) -> (Vec<crate::store::DocumentRecord>, Option<String>) {
        let encoded = urlencoding_encode(q);
        let url = format!(
            "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&srlimit=10&utf8=1&format=json",
            encoded
        );
        let resp = match api_client.get(&url).send().await {
            Ok(r) if r.status().is_success() => r,
            _ => return (Vec::new(), None),
        };
        let json = match resp.json::<serde_json::Value>().await {
            Ok(j) => j,
            Err(_) => return (Vec::new(), None),
        };
        let suggestion = json
            .get("query")
            .and_then(|qv| qv.get("searchinfo"))
            .and_then(|si| si.get("suggestion"))
            .and_then(|s| s.as_str())
            .map(|s| s.to_string());

        let items = match json
            .get("query")
            .and_then(|qv| qv.get("search"))
            .and_then(|s| s.as_array())
        {
            Some(arr) => arr,
            None => return (Vec::new(), suggestion),
        };

        let mut docs = Vec::new();
        for (idx, item) in items.iter().enumerate() {
            let title = item
                .get("title")
                .and_then(|t| t.as_str())
                .unwrap_or_default()
                .to_string();
            if title.is_empty() {
                continue;
            }
            let raw_snip_html = item
                .get("snippet")
                .and_then(|s| s.as_str())
                .unwrap_or_default();
            let clean_snip = strip_html_tags(raw_snip_html);
            let page_url = format!(
                "https://en.wikipedia.org/wiki/{}",
                urlencoding_encode(&title.replace(' ', "_"))
            );
            let highlighted = if !clean_snip.is_empty() {
                Some(highlight_snippets(&clean_snip, query_terms, 240))
            } else {
                None
            };

            docs.push(crate::store::DocumentRecord {
                id: (idx + 1) as i64,
                source_id: 0,
                url: page_url,
                title,
                description: clean_snip.clone(),
                content_hash: String::new(),
                lang: "en".to_string(),
                word_count: clean_snip.split_whitespace().count() as i64,
                fetched_at: chrono::Utc::now().to_rfc3339(),
                pinned: false,
                tags: vec!["Web".to_string(), "Wikipedia".to_string()],
                snippet: highlighted,
                score: Some(1.0 / (idx as f32 + 1.0)),
                source_kind: Some("web".to_string()),
                source_label: Some("en.wikipedia.org".to_string()),
                sub_pages: Vec::new(),
                thumbnail: None,
                img_src: None,
                published_date: None,
                engine: Some("Wikipedia".to_string()),
            });
        }
        (docs, suggestion)
    }

    let (docs, suggestion) = fetch_wiki_list(api_client, query, query_terms).await;
    if !docs.is_empty() {
        return docs;
    }
    if let Some(sugg) = suggestion {
        let mut retry_terms = query_terms.to_vec();
        retry_terms.push(sugg.to_lowercase());
        let (retry_docs, _) = fetch_wiki_list(api_client, &sugg, &retry_terms).await;
        if !retry_docs.is_empty() {
            return retry_docs;
        }
    }
    Vec::new()
}

pub async fn populate_branches_for_top_result(
    _client: &reqwest::Client,
    results: &mut Vec<crate::store::DocumentRecord>,
) {
    if results.is_empty() {
        return;
    }

    // If Yahoo already provided rich inline sitelinks, keep them without blocking on extra HTTP calls
    if results[0].sub_pages.len() >= 2 {
        if results[0].sub_pages.len() > 6 {
            results[0].sub_pages.truncate(6);
        }
        return;
    }

    let top_url = results[0].url.clone();
    let parsed_top = match url::Url::parse(&top_url) {
        Ok(u) => u,
        Err(_) => return,
    };

    let top_host = match parsed_top.host_str() {
        Some(h) => h.to_lowercase(),
        None => return,
    };

    let host_parts: Vec<&str> = top_host.split('.').collect();
    let base_domain = if host_parts.len() >= 2 {
        format!(
            "{}.{}",
            host_parts[host_parts.len() - 2],
            host_parts[host_parts.len() - 1]
        )
    } else {
        top_host.clone()
    };

    let mut branches: Vec<crate::store::SubPageBranch> = results[0].sub_pages.clone();
    let mut absorbed_indices = Vec::new();

    for (i, r) in results.iter().enumerate().skip(1) {
        if let Ok(u) = url::Url::parse(&r.url) {
            if let Some(h) = u.host_str() {
                if h.to_lowercase().contains(&base_domain) && r.url != top_url {
                    let clean_title = r
                        .title
                        .split(" - ")
                        .next()
                        .unwrap_or(&r.title)
                        .split(" | ")
                        .next()
                        .unwrap_or(&r.title)
                        .trim()
                        .to_string();

                    if !clean_title.is_empty()
                        && clean_title != results[0].title
                        && !branches
                            .iter()
                            .any(|b| b.title == clean_title || b.url == r.url)
                    {
                        branches.push(crate::store::SubPageBranch {
                            title: clean_title,
                            url: r.url.clone(),
                            snippet: r
                                .snippet
                                .clone()
                                .or_else(|| Some(format!("Halaman resmi di {}", h))),
                        });
                        absorbed_indices.push(i);
                        if branches.len() >= 6 {
                            break;
                        }
                    }
                }
            }
        }
    }

    if branches.len() >= 2 {
        branches.truncate(6);
        results[0].sub_pages = branches;

        absorbed_indices.sort_unstable_by(|a, b| b.cmp(a));
        for idx in absorbed_indices {
            if idx < results.len() {
                results.remove(idx);
            }
        }
    }
}

pub async fn search_live_web_category(
    query: &str,
    category: &str,
) -> Result<Vec<crate::store::DocumentRecord>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let mut browser_headers = reqwest::header::HeaderMap::new();
    browser_headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static(
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        ),
    );
    browser_headers.insert(
        reqwest::header::ACCEPT_LANGUAGE,
        reqwest::header::HeaderValue::from_static("en-US,en;q=0.9,id;q=0.8"),
    );

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
        .default_headers(browser_headers)
        .timeout(std::time::Duration::from_secs(7))
        .build()
        .map_err(|e| e.to_string())?;

    let api_client = reqwest::Client::builder()
        .user_agent("QoriBrowser/1.0 (Local-First Desktop Search)")
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .map_err(|e| e.to_string())?;

    let encoded = urlencoding_encode(trimmed);
    let parsed_criteria = parse_search_syntax(trimmed);
    let query_terms = [parsed_criteria.terms, parsed_criteria.phrases].concat();

    match category {
        "images" => {
            let imgs = search_wikimedia_images(&api_client, trimmed).await;
            return Ok(imgs);
        }
        "videos" => {
            let vid_url = format!("https://www.bing.com/videos/search?q={}&setlang=en", encoded);
            if let Ok(resp) = client.get(&vid_url).send().await {
                if resp.status().is_success() {
                    if let Ok(html) = resp.text().await {
                        let vids = parse_bing_videos(&html);
                        if !vids.is_empty() {
                            return Ok(vids);
                        }
                    }
                }
            }
        }
        "news" => {
            let news_url = format!("https://www.bing.com/news/search?q={}&setlang=en", encoded);
            if let Ok(resp) = client.get(&news_url).send().await {
                if resp.status().is_success() {
                    if let Ok(html) = resp.text().await {
                        let articles = parse_bing_news(&html, &query_terms);
                        if !articles.is_empty() {
                            return Ok(articles);
                        }
                    }
                }
            }
            let yahoo_news_url = format!("https://news.search.yahoo.com/search?p={}", encoded);
            if let Ok(resp) = client.get(&yahoo_news_url).send().await {
                if resp.status().is_success() {
                    if let Ok(html) = resp.text().await {
                        let articles = parse_yahoo_results(&html, &query_terms);
                        if !articles.is_empty() {
                            return Ok(articles);
                        }
                    }
                }
            }
        }
        _ => {}
    }

    // Primary general web search: Yahoo Search (regional + global fallback, typo-tolerant & fast)
    let yahoo_urls = [
        format!("https://id.search.yahoo.com/search?p={}", encoded),
        format!("https://search.yahoo.com/search?p={}", encoded),
    ];

    for y_url in yahoo_urls {
        if let Ok(resp) = client.get(&y_url).send().await {
            if resp.status().is_success() {
                if let Ok(html) = resp.text().await {
                    let mut results = parse_yahoo_results(&html, &query_terms);
                    if !results.is_empty() {
                        populate_branches_for_top_result(&client, &mut results).await;
                        return Ok(results);
                    }
                }
            }
        }
    }

    // Fallback: Wikipedia Search API with automatic spellcheck suggestion retry
    let wiki_docs = search_wikipedia_fallback(&api_client, trimmed, &query_terms).await;
    Ok(wiki_docs)
}

pub async fn search_live_web(query: &str) -> Result<Vec<crate::store::DocumentRecord>, String> {
    search_live_web_category(query, "general").await
}

fn urlencoding_encode(s: &str) -> String {
    let mut encoded = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            b' ' => encoded.push('+'),
            _ => {
                encoded.push_str(&format!("%{:02X}", b));
            }
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_query_parsing_syntax() {
        let raw = "\"personal search\" rust -cloud site:artcraft.com tag:design before:2026-11-01";
        let parsed = parse_search_syntax(raw);

        assert_eq!(parsed.phrases, vec!["personal search"]);
        assert_eq!(parsed.terms, vec!["rust"]);
        assert_eq!(parsed.excludes, vec!["cloud"]);
        assert_eq!(parsed.site, Some("artcraft.com".to_string()));
        assert_eq!(parsed.tag, Some("design".to_string()));
        assert_eq!(parsed.before_date, Some("2026-11-01".to_string()));
    }

    #[test]
    fn test_rrf_fusion() {
        let bm25_ranks = vec![1, 2, 3, 4];
        let vector_ranks = vec![2, 4, 1, 5];

        let fused = reciprocal_rank_fusion(&bm25_ranks, &vector_ranks, 60.0);

        // Document 2 is rank 2 in BM25 and rank 1 in vector, so it should rank highest!
        assert_eq!(fused[0].0, 2);
        assert!(fused[0].1 > fused[1].1);
    }

    #[test]
    fn test_snippet_highlighting() {
        let text = "Qori gives you an air-gapped search engine running 100% locally on your machine.";
        let terms = vec!["air-gapped".to_string(), "locally".to_string()];
        let highlighted = highlight_snippets(text, &terms, 200);

        assert!(
            highlighted.contains("<mark>air-gapped</mark>")
                || highlighted.contains("<mark>Air-gapped</mark>")
        );
        assert!(highlighted.contains("<mark>locally</mark>"));
    }

    #[test]
    fn test_yahoo_redirect_and_utf8_highlighting() {
        let raw = "https://r.search.yahoo.com/_ylt=abc/RV=2/RE=1797/RO=10/RU=https%3a%2f%2fwww.youtube.com%2f/RK=2/RS=xyz";
        assert_eq!(decode_yahoo_redirect_url(raw), "https://www.youtube.com/");

        // Ensure multi-byte UTF-8 characters never panic on slice boundaries
        let utf8_text = "Video › Musik · Café — 日本語のテキストと絵文字 🎬 YouTube streaming platform terbaik untuk semua kreator.";
        let highlighted = highlight_snippets(utf8_text, &["youtube".to_string()], 45);
        assert!(!highlighted.is_empty());
    }

    #[tokio::test]
    async fn test_live_web_search_resilience() {
        // Must never panic, even if offline, and verify typo query handling when online
        let res = search_live_web("youtbe").await;
        assert!(res.is_ok());
        let docs = res.unwrap();
        if !docs.is_empty() {
            println!("Top result for 'youtbe': {} -> {} (sub_pages: {})", docs[0].title, docs[0].url, docs[0].sub_pages.len());
        }
    }
}
