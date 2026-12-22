use serde::Serialize;
use std::sync::Mutex;
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder},
    window::Color,
    AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, Rect, Url, WebviewUrl,
};

#[derive(Default)]
pub struct BrowserState {
    pub inner: Mutex<BrowserManager>,
}

#[derive(Default)]
pub struct BrowserManager {
    pub active_visible_label: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebTabPageLoadPayload {
    pub tab_id: String,
    pub url: String,
    pub loading: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebTabTitlePayload {
    pub tab_id: String,
    pub title: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebTabNewWindowPayload {
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebTabOpenResult {
    pub label: String,
    pub current_url: String,
}

pub fn webview_label_for_tab(tab_id: &str) -> String {
    let sanitized: String = tab_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("webtab-{sanitized}")
}

pub fn normalize_external_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Empty URL".to_string());
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    Url::parse(&with_scheme).map_err(|e| format!("Invalid URL '{with_scheme}': {e}"))
}

fn make_bounds(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x.max(0.0), y.max(0.0)).into(),
        size: LogicalSize::new(width.max(1.0), height.max(1.0)).into(),
    }
}

fn hide_other_webtabs(app: &AppHandle, keep_label: Option<&str>) {
    if let Some(window) = app.get_window("main") {
        for w in window.webviews() {
            let lbl = w.label();
            if lbl.starts_with("webtab-") && Some(lbl) != keep_label {
                let _ = w.hide();
            }
        }
    }
}

#[tauri::command]
pub async fn webtab_open(
    app: AppHandle,
    browser_state: tauri::State<'_, BrowserState>,
    tab_id: String,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    navigate_if_exists: bool,
    visible: bool,
) -> Result<WebTabOpenResult, String> {
    let parsed_url = normalize_external_url(&url)?;
    let label = webview_label_for_tab(&tab_id);
    let bounds = make_bounds(x, y, width, height);

    {
        let mut guard = browser_state
            .inner
            .lock()
            .map_err(|_| "Browser state lock poisoned".to_string())?;
        if visible {
            guard.active_visible_label = Some(label.clone());
        } else if guard.active_visible_label.as_deref() == Some(label.as_str()) {
            guard.active_visible_label = None;
        }
    }

    if visible {
        hide_other_webtabs(&app, Some(&label));
    }

    // Reuse existing child webview for this tab if already mounted
    if let Some(existing) = app.get_webview(&label) {
        existing.set_bounds(bounds).map_err(|e| e.to_string())?;
        if navigate_if_exists {
            existing
                .navigate(parsed_url.clone())
                .map_err(|e| e.to_string())?;
        }
        if visible {
            existing.show().map_err(|e| e.to_string())?;
            let _ = existing.set_focus();
        } else {
            existing.hide().map_err(|e| e.to_string())?;
        }
        let current_url = existing
            .url()
            .map(|u| u.to_string())
            .unwrap_or_else(|_| parsed_url.to_string());
        return Ok(WebTabOpenResult { label, current_url });
    }

    let window = app
        .get_window("main")
        .ok_or_else(|| "Main browser window not found".to_string())?;

    let app_for_load = app.clone();
    let tab_id_for_load = tab_id.clone();

    let app_for_title = app.clone();
    let tab_id_for_title = tab_id.clone();

    let app_for_popup = app.clone();

    let label_clone = label.clone();
    let parsed_for_builder = parsed_url.clone();

    let created_webview = tokio::task::spawn_blocking(move || {
        let builder = WebviewBuilder::new(&label_clone, WebviewUrl::External(parsed_for_builder))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .background_color(Color(10, 11, 14, 255))
            .zoom_hotkeys_enabled(true)
            .enable_clipboard_access()
            .on_page_load(move |_webview, payload| {
                let loading = matches!(payload.event(), PageLoadEvent::Started);
                let _ = app_for_load.emit_to(
                    EventTarget::webview("main"),
                    "webtab-page-load",
                    WebTabPageLoadPayload {
                        tab_id: tab_id_for_load.clone(),
                        url: payload.url().to_string(),
                        loading,
                    },
                );
            })
            .on_document_title_changed(move |webview, title| {
                let app_inner = app_for_title.clone();
                let tab_inner = tab_id_for_title.clone();
                std::thread::spawn(move || {
                    let current_url = webview.url().ok().map(|u| u.to_string());
                    let _ = app_inner.emit_to(
                        EventTarget::webview("main"),
                        "webtab-title-changed",
                        WebTabTitlePayload {
                            tab_id: tab_inner,
                            title,
                            url: current_url,
                        },
                    );
                });
            })
            .on_new_window(move |new_url, _features| {
                let scheme = new_url.scheme();
                if scheme == "http" || scheme == "https" {
                    let _ = app_for_popup.emit_to(
                        EventTarget::webview("main"),
                        "webtab-new-window",
                        WebTabNewWindowPayload {
                            url: new_url.to_string(),
                        },
                    );
                }
                NewWindowResponse::Deny
            });

        window.add_child(
            builder,
            LogicalPosition::new(x.max(0.0), y.max(0.0)),
            LogicalSize::new(width.max(1.0), height.max(1.0)),
        )
    })
    .await
    .map_err(|e| format!("Webview spawn task failed: {e}"))?
    .map_err(|e| format!("Failed to attach child webview: {e}"))?;

    // Re-verify visibility after async creation in case user switched tabs or opened a modal
    let should_show = {
        let guard = browser_state
            .inner
            .lock()
            .map_err(|_| "Browser state lock poisoned".to_string())?;
        visible && guard.active_visible_label.as_deref() == Some(label.as_str())
    };

    if should_show {
        hide_other_webtabs(&app, Some(&label));
        let _ = created_webview.show();
        let _ = created_webview.set_focus();
    } else {
        let _ = created_webview.hide();
    }

    Ok(WebTabOpenResult {
        label,
        current_url: parsed_url.to_string(),
    })
}

#[tauri::command]
pub async fn webtab_navigate(app: AppHandle, tab_id: String, url: String) -> Result<(), String> {
    let parsed_url = normalize_external_url(&url)?;
    let label = webview_label_for_tab(&tab_id);
    if let Some(webview) = app.get_webview(&label) {
        webview.navigate(parsed_url).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn webtab_set_bounds(
    app: AppHandle,
    tab_id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let label = webview_label_for_tab(&tab_id);
    if let Some(webview) = app.get_webview(&label) {
        webview
            .set_bounds(make_bounds(x, y, width, height))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn webtab_set_visible(
    app: AppHandle,
    browser_state: tauri::State<'_, BrowserState>,
    tab_id: String,
    visible: bool,
) -> Result<(), String> {
    let label = webview_label_for_tab(&tab_id);
    {
        let mut guard = browser_state
            .inner
            .lock()
            .map_err(|_| "Browser state lock poisoned".to_string())?;
        if visible {
            guard.active_visible_label = Some(label.clone());
        } else if guard.active_visible_label.as_deref() == Some(label.as_str()) {
            guard.active_visible_label = None;
        }
    }

    if visible {
        hide_other_webtabs(&app, Some(&label));
    }

    if let Some(webview) = app.get_webview(&label) {
        if visible {
            webview.show().map_err(|e| e.to_string())?;
        } else {
            webview.hide().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn webtab_hide_all(
    app: AppHandle,
    browser_state: tauri::State<'_, BrowserState>,
) -> Result<(), String> {
    if let Ok(mut guard) = browser_state.inner.lock() {
        guard.active_visible_label = None;
    }
    hide_other_webtabs(&app, None);
    Ok(())
}

#[tauri::command]
pub async fn webtab_close(
    app: AppHandle,
    browser_state: tauri::State<'_, BrowserState>,
    tab_id: String,
) -> Result<(), String> {
    let label = webview_label_for_tab(&tab_id);
    if let Ok(mut guard) = browser_state.inner.lock() {
        if guard.active_visible_label.as_deref() == Some(label.as_str()) {
            guard.active_visible_label = None;
        }
    }
    if let Some(webview) = app.get_webview(&label) {
        webview.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn webtab_action(app: AppHandle, tab_id: String, action: String) -> Result<(), String> {
    let label = webview_label_for_tab(&tab_id);
    if let Some(webview) = app.get_webview(&label) {
        match action.as_str() {
            "reload" => webview.reload().map_err(|e| e.to_string())?,
            "back" => webview
                .eval("window.history.back()")
                .map_err(|e| e.to_string())?,
            "forward" => webview
                .eval("window.history.forward()")
                .map_err(|e| e.to_string())?,
            _ => return Err(format!("Unsupported webtab action: {action}")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_webview_label_sanitization() {
        assert_eq!(webview_label_for_tab("tab-1"), "webtab-tab-1");
        assert_eq!(
            webview_label_for_tab("tab:special/id 99"),
            "webtab-tab_special_id_99"
        );
    }

    #[test]
    fn test_normalize_external_url() {
        assert_eq!(
            normalize_external_url("github.com").unwrap().as_str(),
            "https://github.com/"
        );
        assert_eq!(
            normalize_external_url("https://github.com/explore")
                .unwrap()
                .as_str(),
            "https://github.com/explore"
        );
        assert!(normalize_external_url("   ").is_err());
    }
}
