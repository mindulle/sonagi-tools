#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod windows;

use serde::Serialize;
use sonagi_desktop_widget::core::{
    self, NavigationDecision, NotificationRateLimiter, ProbeAssessment, ProbeFailureKind,
    WidgetState, WorkArea,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, RunEvent, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent, Wry,
};
use tauri_plugin_notification::NotificationExt;

const MAIN_WINDOW_LABEL: &str = "main";
const TRAY_ID: &str = "sonagi-widget-tray";
const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);
const PROBE_CONNECT_TIMEOUT: Duration = Duration::from_millis(2500);
const PROBE_TOTAL_TIMEOUT: Duration = Duration::from_millis(4500);
#[cfg(windows)]
const RESUME_DEBOUNCE: Duration = Duration::from_secs(3);
#[cfg(windows)]
const RESUME_FOLLOWUP_DELAY: Duration = Duration::from_millis(2500);

/// Read-only DOM check run on remote page loads to detect when WebView2 itself
/// landed on a Cloudflare Error 1033 / Tunnel error page OR Windows WebView2's
/// built-in Chromium/Edge network error DOM (for example via a stale Chromium
/// HostResolver entry or failed navigation whose URL stays on the target HTTPS
/// origin), without exposing any IPC to remote pages.
const DOM_ERROR_DETECTOR_JS: &str = r#"(function(){
  try {
    var docUrl = String(document.URL || "").toLowerCase();
    var isBuiltInNetError = Boolean(
      document.getElementById("main-frame-error") ||
      (document.body && document.body.classList && document.body.classList.contains("neterror")) ||
      docUrl.indexOf("chrome-error://") === 0 ||
      docUrl.indexOf("edge-error://") === 0
    );
    if (isBuiltInNetError) {
      document.title = "__SONAGI_NETERROR__";
      return;
    }
    var title = (document.title || "").toLowerCase();
    var bodyText = ((document.body && document.body.innerText) || "").trim();
    var lowerText = bodyText.slice(0, 512).toLowerCase();
    var hasCfDom = Boolean(
      document.getElementById("cf-error-details") ||
      document.querySelector(".cf-error-code") ||
      document.querySelector(".cf-error-overview")
    );
    var isShortCf1033 = bodyText.length <= 256 && (
      lowerText === "error code: 1033" ||
      lowerText.indexOf("error code: 1033") !== -1 ||
      lowerText.indexOf("cloudflare tunnel error") !== -1 ||
      lowerText.indexOf("argo tunnel error") !== -1
    );
    var isCfErrorTitle = (
      title.indexOf("cloudflare tunnel error") !== -1 ||
      title.indexOf("argo tunnel error") !== -1 ||
      title.indexOf("error code: 1033") !== -1 ||
      title.indexOf("error 1033") !== -1 ||
      (title.indexOf("1033") !== -1 && title.indexOf("cloudflare") !== -1) ||
      title.indexOf("| 530:") !== -1
    );
    if (hasCfDom || isShortCf1033 || isCfErrorTitle) {
      document.title = "__SONAGI_CLOUDFLARE_ERROR__";
    }
  } catch (_) {}
})();"#;

enum RecoveryCommand {
    RetryNow,
    Stop,
}

#[derive(Debug, Clone, Serialize)]
struct RecoverySnapshot {
    active: bool,
    target_url: Option<String>,
    attempt: u32,
    probing: bool,
    next_retry_ms: u64,
    status_code: Option<u16>,
    failure_kind: Option<ProbeFailureKind>,
    headline: String,
    detail: String,
}

impl Default for RecoverySnapshot {
    fn default() -> Self {
        Self {
            active: false,
            target_url: None,
            attempt: 0,
            probing: false,
            next_retry_ms: 0,
            status_code: None,
            failure_kind: None,
            headline: "Tailscale 연결 대기 중...".to_string(),
            detail: "연결 상태를 확인하고 있습니다...".to_string(),
        }
    }
}

struct RecoveryController {
    generation: AtomicU64,
    snapshot: Mutex<RecoverySnapshot>,
    wake_tx: Mutex<Option<mpsc::Sender<RecoveryCommand>>>,
    #[cfg(windows)]
    last_resume_at: Mutex<Option<Instant>>,
}

impl RecoveryController {
    fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            snapshot: Mutex::new(RecoverySnapshot::default()),
            wake_tx: Mutex::new(None),
            #[cfg(windows)]
            last_resume_at: Mutex::new(None),
        }
    }

    fn current_snapshot(&self) -> RecoverySnapshot {
        self.snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    fn update_and_emit(&self, app: &AppHandle, next: RecoverySnapshot) {
        if let Ok(mut guard) = self.snapshot.lock() {
            *guard = next.clone();
        }
        emit_recovery_snapshot(app, &next);
    }
}

struct AppState {
    inner: Mutex<RuntimeState>,
    recovery: Arc<RecoveryController>,
    reminder_limiter: Mutex<NotificationRateLimiter>,
    state_path: PathBuf,
    exe_path: PathBuf,
    is_packaged_msix: bool,
}

struct RuntimeState {
    data: WidgetState,
    always_on_top_item: CheckMenuItem<Wry>,
    lock_item: CheckMenuItem<Wry>,
    open_in_browser_item: MenuItem<Wry>,
    autostart_item: Option<CheckMenuItem<Wry>>,
    last_save: Instant,
}

#[derive(Debug, Clone, Serialize)]
struct WidgetConfig {
    custom_url: Option<String>,
    is_packaged_msix: bool,
    version: String,
}

#[derive(Debug, Clone, Serialize)]
struct ConnectOutcome {
    url: String,
    reachable: bool,
    status_code: Option<u16>,
    detail: String,
}

fn main() {
    tauri::Builder::default()
        // Remote capability intentionally denies `plugin:opener|open_url`; disable opener's
        // injected click interceptor so `target="_blank"` links flow to Rust `.on_new_window`
        // instead of being swallowed by `init-iife.js`.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            get_widget_config,
            get_recovery_status,
            set_dashboard_url,
            open_local_mode,
            retry_dashboard_url,
            send_sonagi_reminder,
        ])
        .setup(|app| {
            setup_app(app)?;
            Ok(())
        })
        .on_window_event(handle_window_event)
        .build(tauri::generate_context!())
        .expect("failed to build SONAGI desktop widget")
        .run(|app, event| {
            if matches!(event, RunEvent::ExitRequested { .. } | RunEvent::Exit) {
                stop_recovery(app);
                sync_bounds(app);
            }
        });
}

fn is_packaged_msix() -> bool {
    #[cfg(windows)]
    {
        windows::is_packaged_msix()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn require_trusted_local_origin(window: &WebviewWindow) -> Result<(), String> {
    let current = window
        .url()
        .map_err(|err| format!("failed to inspect webview origin: {err}"))?;
    if !core::is_trusted_local_origin(current.as_str()) {
        return Err("이 명령은 내장 로컬 위젯 화면에서만 사용할 수 있습니다.".to_string());
    }
    Ok(())
}

fn require_trusted_lab_origin(window: &WebviewWindow) -> Result<(), String> {
    let current = window
        .url()
        .map_err(|err| format!("failed to inspect webview origin: {err}"))?;
    if !core::is_trusted_lab_origin(current.as_str()) {
        return Err(
            "reminder notifications are only allowed from https://lab.sonagi.space".to_string(),
        );
    }
    Ok(())
}

#[tauri::command]
fn get_widget_config(app: AppHandle, window: WebviewWindow) -> Result<WidgetConfig, String> {
    require_trusted_local_origin(&window)?;
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "앱 상태를 찾을 수 없습니다.".to_string())?;
    let custom_url = state
        .inner
        .lock()
        .map_err(|_| "앱 상태 잠금에 실패했습니다.".to_string())?
        .data
        .custom_url
        .clone();
    Ok(WidgetConfig {
        custom_url,
        is_packaged_msix: state.is_packaged_msix,
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

#[tauri::command]
fn get_recovery_status(app: AppHandle, window: WebviewWindow) -> Result<RecoverySnapshot, String> {
    require_trusted_local_origin(&window)?;
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "앱 상태를 찾을 수 없습니다.".to_string())?;
    Ok(state.recovery.current_snapshot())
}

#[tauri::command]
async fn set_dashboard_url(
    app: AppHandle,
    window: WebviewWindow,
    url: String,
) -> Result<ConnectOutcome, String> {
    require_trusted_local_origin(&window)?;
    let normalized = core::validate_dashboard_url(&url).map_err(str::to_string)?;

    stop_recovery(&app);

    if let Some(state) = app.try_state::<AppState>() {
        let mut runtime = state
            .inner
            .lock()
            .map_err(|_| "앱 상태 잠금에 실패했습니다.".to_string())?;
        runtime.data.custom_url = Some(normalized.clone());
        let _ = runtime.open_in_browser_item.set_enabled(true);
        persist_now(&state, &mut runtime);
    }

    let assessment = probe_url_health(&normalized).await;
    if configured_custom_url(&app).as_deref() == Some(normalized.as_str()) {
        if assessment.healthy {
            navigate_or_reload_on_main(&app, normalized.clone());
        } else {
            start_recovery(
                &app,
                normalized.clone(),
                Some(assessment.clone()),
                Some(Duration::from_millis(core::INITIAL_RETRY_DELAY_MS)),
            );
        }
    }

    Ok(ConnectOutcome {
        url: normalized,
        reachable: assessment.healthy,
        status_code: assessment.status_code,
        detail: assessment.detail,
    })
}

#[tauri::command]
fn open_local_mode(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    require_trusted_local_origin(&window)?;
    stop_recovery(&app);
    navigate_or_reload_on_main(&app, core::local_index_url().to_string());
    Ok(())
}

#[tauri::command]
fn retry_dashboard_url(app: AppHandle, window: WebviewWindow) -> Result<RecoverySnapshot, String> {
    require_trusted_local_origin(&window)?;
    let saved_url = configured_custom_url(&app);

    let Some(normalized) = saved_url else {
        stop_recovery(&app);
        navigate_or_reload_on_main(&app, core::local_index_url().to_string());
        return Err("저장된 대시보드 URL이 없습니다.".to_string());
    };

    Ok(wake_or_start_recovery(&app, normalized))
}

#[tauri::command]
fn send_sonagi_reminder(
    app: AppHandle,
    window: WebviewWindow,
    title: String,
    body: String,
) -> Result<(), String> {
    require_trusted_lab_origin(&window)?;
    let reminder = core::sanitize_reminder_notification(&title, &body).map_err(str::to_string)?;

    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "앱 상태를 찾을 수 없습니다.".to_string())?;
    let allowed = state
        .reminder_limiter
        .lock()
        .map_err(|_| "알림 속도 제한기 잠금에 실패했습니다.".to_string())?
        .check_and_record(Instant::now());
    if !allowed {
        return Err("reminder notification rate limit exceeded".to_string());
    }

    let mut builder = app.notification().builder().title(reminder.title);
    if !reminder.body.is_empty() {
        builder = builder.body(reminder.body);
    }
    builder
        .show()
        .map_err(|err| format!("failed to show notification: {err}"))?;
    Ok(())
}

fn setup_app(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let state_path = resolve_state_path();
    let mut data = WidgetState::load_from_path(&state_path);
    let exe_path = std::env::current_exe().unwrap_or_default();
    let packaged = is_packaged_msix();

    // Sanitize any persisted custom URL before constructing UI or menu state.
    data.custom_url = data
        .custom_url
        .as_deref()
        .and_then(|raw| core::validate_dashboard_url(raw).ok());

    let work_area = primary_logical_work_area(app.handle());
    let bounds = core::initial_bounds(&data, work_area);
    data.x = Some(bounds.x);
    data.y = Some(bounds.y);
    data.width = bounds.width;
    data.height = bounds.height;

    // Keep HKCU Run entry aligned with persisted state ONLY when unpackaged.
    // MSIX packages declare <desktop:StartupTask> in AppxManifest.xml instead.
    #[cfg(windows)]
    if core::should_use_registry_autostart(packaged) {
        if let Err(err) =
            windows::set_autostart(data.autostart, exe_path.to_string_lossy().as_ref())
        {
            eprintln!("autostart sync failed: {err}");
        }
    }

    let show_hide_item = MenuItem::with_id(
        app,
        "toggle-visibility",
        "위젯 표시 / 숨기기",
        true,
        None::<&str>,
    )?;
    let always_on_top_item = CheckMenuItem::with_id(
        app,
        "toggle-always-on-top",
        "입력용 앞으로 가져오기 (항상 위 토글)",
        true,
        data.always_on_top,
        None::<&str>,
    )?;
    let lock_item = CheckMenuItem::with_id(
        app,
        "toggle-lock",
        "창 위치 잠금 / 이동 허용",
        true,
        data.locked,
        None::<&str>,
    )?;
    let refresh_item = MenuItem::with_id(app, "refresh", "새로고침", true, None::<&str>)?;
    let reset_position_item =
        MenuItem::with_id(app, "reset-position", "창 위치 초기화", true, None::<&str>)?;
    let open_local_mode_item = MenuItem::with_id(
        app,
        "open-local-mode",
        "대시보드 URL 설정 / 로컬 모드",
        true,
        None::<&str>,
    )?;
    let open_in_browser_item = MenuItem::with_id(
        app,
        "open-in-browser",
        "브라우저에서 열기",
        data.custom_url.is_some(),
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;

    let (menu, autostart_item) = if packaged {
        let startup_settings_item = MenuItem::with_id(
            app,
            "open-startup-settings",
            "Windows 시작 시 자동 실행 (설정 열기)",
            true,
            None::<&str>,
        )?;
        let menu = Menu::with_items(
            app,
            &[
                &show_hide_item,
                &always_on_top_item,
                &lock_item,
                &refresh_item,
                &reset_position_item,
                &open_local_mode_item,
                &open_in_browser_item,
                &startup_settings_item,
                &separator,
                &quit_item,
            ],
        )?;
        (menu, None)
    } else {
        let item = CheckMenuItem::with_id(
            app,
            "toggle-autostart",
            "Windows 시작 시 자동 실행",
            true,
            data.autostart,
            None::<&str>,
        )?;
        let menu = Menu::with_items(
            app,
            &[
                &show_hide_item,
                &always_on_top_item,
                &lock_item,
                &refresh_item,
                &reset_position_item,
                &open_local_mode_item,
                &open_in_browser_item,
                &item,
                &separator,
                &quit_item,
            ],
        )?;
        (menu, Some(item))
    };

    let startup_custom_url = data.custom_url.clone();

    app.manage(AppState {
        inner: Mutex::new(RuntimeState {
            data: data.clone(),
            always_on_top_item,
            lock_item,
            open_in_browser_item,
            autostart_item,
            last_save: Instant::now(),
        }),
        recovery: Arc::new(RecoveryController::new()),
        reminder_limiter: Mutex::new(NotificationRateLimiter::default()),
        state_path: state_path.clone(),
        exe_path,
        is_packaged_msix: packaged,
    });

    // Default to bundled local widget mode when no custom URL is configured,
    // making zero outbound network requests on first launch.
    // When a custom URL IS configured, open the calm local waiting screen first
    // and probe HTTP health from Rust before WebView2 touches the remote host;
    // this prevents WebView2 from getting stuck on Cloudflare Error 1033 or
    // caching a stale public DNS IP while Tailscale finishes starting on boot.
    let initial_url = match startup_custom_url.as_deref() {
        Some(_) => WebviewUrl::App(PathBuf::from(core::FALLBACK_FILE)),
        None => WebviewUrl::App(PathBuf::from(core::INDEX_FILE)),
    };

    let nav_app = app.handle().clone();
    let page_load_app = app.handle().clone();
    let title_app = app.handle().clone();
    let window = WebviewWindowBuilder::new(app, MAIN_WINDOW_LABEL, initial_url)
        .title("Sonagi Desktop Widget")
        // Tauri accepts logical pixels here; clamp/placement math and state.json
        // also use logical pixels. Do not mix in physical monitor coordinates.
        .position(bounds.x as f64, bounds.y as f64)
        .inner_size(bounds.width as f64, bounds.height as f64)
        .min_inner_size(
            core::WINDOW_MIN_WIDTH as f64,
            core::WINDOW_MIN_HEIGHT as f64,
        )
        .decorations(false)
        .skip_taskbar(true)
        .resizable(!data.locked)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(data.always_on_top)
        .visible(false)
        .on_navigation(move |url| {
            let custom_url = configured_custom_url(&nav_app);
            match core::navigation_decision_with_custom_url(url.as_str(), custom_url.as_deref()) {
                NavigationDecision::Allow => true,
                NavigationDecision::OpenExternal => {
                    let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
                    false
                }
                NavigationDecision::Deny => false,
            }
        })
        .on_page_load(move |webview_window, payload| {
            if payload.event() != PageLoadEvent::Finished {
                return;
            }
            let loaded_url = payload.url().as_str();
            if core::is_local_fallback_page(loaded_url) {
                if let Some(state) = page_load_app.try_state::<AppState>() {
                    let snap = state.recovery.current_snapshot();
                    emit_recovery_snapshot(&page_load_app, &snap);
                }
                return;
            }
            if core::is_trusted_local_origin(loaded_url) {
                return;
            }
            let Some(custom_url) = configured_custom_url(&page_load_app) else {
                return;
            };
            if core::is_webview_error_url(loaded_url) {
                let assessment = ProbeAssessment::connection_failed(
                    &custom_url,
                    "페이지를 불러오지 못했습니다 — 네트워크 또는 Tailscale 연결 대기 중",
                );
                ensure_recovery_started(
                    &page_load_app,
                    custom_url,
                    assessment,
                    Some(Duration::from_millis(core::INITIAL_RETRY_DELAY_MS)),
                );
                return;
            }
            let _ = webview_window.eval(DOM_ERROR_DETECTOR_JS);
        })
        .on_document_title_changed(move |webview_window, title| {
            if let Ok(current) = webview_window.url() {
                if core::is_trusted_local_origin(current.as_str()) {
                    return;
                }
            }
            let Some(custom_url) = configured_custom_url(&title_app) else {
                return;
            };
            let Some(assessment) = core::assess_error_page_title(&custom_url, &title) else {
                return;
            };
            ensure_recovery_started(
                &title_app,
                custom_url,
                assessment,
                Some(Duration::from_millis(core::INITIAL_RETRY_DELAY_MS)),
            );
        })
        .on_new_window(|url, _features| {
            // target="_blank" links must go to the system browser; never spawn a second Tauri window.
            if core::should_open_new_window_external(url.as_str()) {
                let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
            }
            NewWindowResponse::Deny
        })
        .build()?;

    #[cfg(windows)]
    {
        let resume_app = app.handle().clone();
        windows::set_resume_handler(move || {
            handle_system_resume(resume_app.clone());
        });
        windows::set_flags(data.pinned_to_desktop, data.always_on_top, data.locked);
        if let Ok(hwnd) = window.hwnd() {
            if let Err(err) = windows::install(hwnd.0 as isize) {
                eprintln!("desktop pinning setup failed: {err}");
            }
        }
    }

    let _ = window.set_always_on_top(data.always_on_top);

    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        windows::apply_z_order(hwnd.0 as isize, data.always_on_top);
    }

    let _ = window.show();
    let _ = data.save_to_path(&state_path);

    let tray_icon = app.default_window_icon().cloned();
    let mut tray_builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Sonagi Desktop Widget")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_menu_event(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_visibility(tray.app_handle());
            }
        });
    if let Some(icon) = tray_icon {
        tray_builder = tray_builder.icon(icon);
    }
    tray_builder.build(app)?;

    // Begin immediate health probing on startup when a custom dashboard URL is saved.
    if let Some(custom_url) = startup_custom_url {
        start_recovery(app.handle(), custom_url, None, None);
    }

    Ok(())
}

fn configured_custom_url(app: &AppHandle) -> Option<String> {
    app.try_state::<AppState>()
        .and_then(|state| {
            state
                .inner
                .lock()
                .ok()
                .and_then(|runtime| runtime.data.custom_url.clone())
        })
        .and_then(|raw| core::validate_dashboard_url(&raw).ok())
}

fn current_main_url(app: &AppHandle) -> Option<String> {
    app.get_webview_window(MAIN_WINDOW_LABEL)
        .and_then(|window| window.url().ok())
        .map(|url| url.to_string())
}

/// Verify that a completed background probe still targets the currently
/// configured dashboard URL and that the user has not switched into Local Mode
/// (or, when `allow_fallback_page` is false, already entered fallback recovery).
fn probe_target_still_current(
    app: &AppHandle,
    target_url: &str,
    allow_fallback_page: bool,
) -> bool {
    if configured_custom_url(app).as_deref() != Some(target_url) {
        return false;
    }
    let now_url = current_main_url(app).unwrap_or_default();
    if core::is_local_index_page(&now_url) {
        return false;
    }
    if !allow_fallback_page && core::is_local_fallback_page(&now_url) {
        return false;
    }
    true
}

fn emit_recovery_snapshot(app: &AppHandle, snapshot: &RecoverySnapshot) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = window.emit(core::RECOVERY_STATUS_EVENT, snapshot);
    }
}

/// Probe a validated HTTPS dashboard URL with a fresh HTTP client and zero
/// keep-alive reuse so stale DNS records (e.g. Cloudflare before Tailscale
/// Split DNS activates) never stick across retries.
async fn probe_url_health(raw: &str) -> ProbeAssessment {
    let Ok(normalized) = core::validate_dashboard_url(raw) else {
        return ProbeAssessment::connection_failed(raw, "유효하지 않은 대시보드 URL입니다.");
    };

    let client = match reqwest::Client::builder()
        .pool_max_idle_per_host(0)
        .connect_timeout(PROBE_CONNECT_TIMEOUT)
        .timeout(PROBE_TOTAL_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent(format!("SonagiDesktopWidget/{}", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(_) => {
            return ProbeAssessment::connection_failed(
                &normalized,
                "연결 확인 클라이언트를 초기화하지 못했습니다.",
            );
        }
    };

    let mut response = match client
        .get(&normalized)
        .header(
            reqwest::header::CACHE_CONTROL,
            "no-cache, no-store, max-age=0",
        )
        .header(reqwest::header::PRAGMA, "no-cache")
        .header(reqwest::header::CONNECTION, "close")
        .header(
            reqwest::header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(err) => {
            let reason = if err.is_timeout() {
                "응답 시간 초과 — Tailscale 또는 네트워크 연결 대기 중"
            } else if err.is_connect() {
                "서버에 연결할 수 없습니다 — Tailscale 또는 네트워크 연결 대기 중"
            } else {
                "네트워크 연결 확인 실패 — 연결 대기 중"
            };
            return ProbeAssessment::connection_failed(&normalized, reason);
        }
    };

    let status_code = response.status().as_u16();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let server_header = response
        .headers()
        .get(reqwest::header::SERVER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);

    let mut body_bytes = Vec::with_capacity(4096);
    while body_bytes.len() < core::PROBE_BODY_SNIPPET_LIMIT {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                let remaining = core::PROBE_BODY_SNIPPET_LIMIT - body_bytes.len();
                let take = chunk.len().min(remaining);
                body_bytes.extend_from_slice(&chunk[..take]);
                if take < chunk.len() {
                    break;
                }
            }
            Ok(None) | Err(_) => break,
        }
    }
    let body_snippet = String::from_utf8_lossy(&body_bytes);

    core::evaluate_http_probe(
        &normalized,
        status_code,
        content_type.as_deref(),
        server_header.as_deref(),
        &body_snippet,
    )
}

fn stop_recovery(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let recovery = Arc::clone(&state.recovery);
    recovery.generation.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut tx_slot) = recovery.wake_tx.lock() {
        if let Some(tx) = tx_slot.take() {
            let _ = tx.send(RecoveryCommand::Stop);
        }
    }
    let mut snapshot = recovery.current_snapshot();
    snapshot.active = false;
    snapshot.probing = false;
    snapshot.next_retry_ms = 0;
    recovery.update_and_emit(app, snapshot);
}

fn wake_or_start_recovery(app: &AppHandle, target_url: String) -> RecoverySnapshot {
    let Some(state) = app.try_state::<AppState>() else {
        return RecoverySnapshot::default();
    };
    let recovery = Arc::clone(&state.recovery);
    let current = recovery.current_snapshot();
    let matches_target =
        current.active && current.target_url.as_deref() == Some(target_url.as_str());

    if matches_target {
        // Release the wake_tx lock before emitting status updates to avoid
        // holding a Mutex across COM/WebView2 calls.
        let woke = recovery
            .wake_tx
            .lock()
            .ok()
            .and_then(|tx_slot| {
                tx_slot
                    .as_ref()
                    .map(|tx| tx.send(RecoveryCommand::RetryNow).is_ok())
            })
            .unwrap_or(false);
        if woke {
            let mut next = current;
            next.probing = true;
            next.next_retry_ms = 0;
            next.detail = "지금 다시 연결을 확인하고 있습니다...".to_string();
            recovery.update_and_emit(app, next.clone());
            return next;
        }
    }

    start_recovery(app, target_url, None, None);
    recovery.current_snapshot()
}

fn ensure_recovery_started(
    app: &AppHandle,
    target_url: String,
    assessment: ProbeAssessment,
    initial_delay: Option<Duration>,
) {
    if let Some(state) = app.try_state::<AppState>() {
        let snap = state.recovery.current_snapshot();
        if snap.active && snap.target_url.as_deref() == Some(target_url.as_str()) {
            let already_on_fallback = current_main_url(app)
                .as_deref()
                .is_some_and(core::is_local_fallback_page);
            if !already_on_fallback {
                navigate_or_reload_on_main(app, core::fallback_url().to_string());
            }
            return;
        }
    }
    start_recovery(app, target_url, Some(assessment), initial_delay);
}

fn start_recovery(
    app: &AppHandle,
    target_url: String,
    initial_assessment: Option<ProbeAssessment>,
    initial_delay: Option<Duration>,
) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let recovery = Arc::clone(&state.recovery);
    let my_gen = recovery.generation.fetch_add(1, Ordering::SeqCst) + 1;

    let (tx, rx) = mpsc::channel();
    if let Ok(mut tx_slot) = recovery.wake_tx.lock() {
        if let Some(old_tx) = tx_slot.replace(tx) {
            let _ = old_tx.send(RecoveryCommand::Stop);
        }
    }

    let initial_snapshot = match initial_assessment {
        Some(ref assessment) => RecoverySnapshot {
            active: true,
            target_url: Some(target_url.clone()),
            attempt: 1,
            probing: initial_delay.is_none(),
            next_retry_ms: initial_delay.map_or(0, |d| d.as_millis() as u64),
            status_code: assessment.status_code,
            failure_kind: assessment.failure_kind,
            headline: assessment.headline.clone(),
            detail: assessment.detail.clone(),
        },
        None => RecoverySnapshot {
            active: true,
            target_url: Some(target_url.clone()),
            attempt: 0,
            probing: initial_delay.is_none(),
            next_retry_ms: initial_delay.map_or(0, |d| d.as_millis() as u64),
            status_code: None,
            failure_kind: None,
            headline: core::waiting_headline(&target_url, None).to_string(),
            detail: "대시보드 연결 상태를 확인하고 있습니다...".to_string(),
        },
    };
    recovery.update_and_emit(app, initial_snapshot);

    // Ensure the main window displays the calm local waiting screen instead of
    // leaving WebView2 stuck on Cloudflare Error 1033 or a broken page.
    let already_on_fallback = current_main_url(app)
        .as_deref()
        .is_some_and(core::is_local_fallback_page);
    if !already_on_fallback {
        navigate_or_reload_on_main(app, core::fallback_url().to_string());
    }

    let handle = app.clone();
    let _ = std::thread::Builder::new()
        .name("sonagi-widget-recovery".to_string())
        .spawn(move || {
            let mut attempt: u32 = if initial_assessment.is_some() { 1 } else { 0 };

            if let Some(delay) = initial_delay {
                match rx.recv_timeout(delay) {
                    Ok(RecoveryCommand::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    Ok(RecoveryCommand::RetryNow) => {
                        attempt = 0;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }

            loop {
                if recovery.generation.load(Ordering::SeqCst) != my_gen {
                    break;
                }

                attempt = attempt.saturating_add(1);
                let mut probing_snap = recovery.current_snapshot();
                probing_snap.active = true;
                probing_snap.target_url = Some(target_url.clone());
                probing_snap.attempt = attempt;
                probing_snap.probing = true;
                probing_snap.next_retry_ms = 0;
                recovery.update_and_emit(&handle, probing_snap);

                let assessment = tauri::async_runtime::block_on(probe_url_health(&target_url));

                if recovery.generation.load(Ordering::SeqCst) != my_gen {
                    break;
                }

                if assessment.healthy {
                    let ready_snap = RecoverySnapshot {
                        active: false,
                        target_url: Some(target_url.clone()),
                        attempt,
                        probing: false,
                        next_retry_ms: 0,
                        status_code: assessment.status_code,
                        failure_kind: None,
                        headline: assessment.headline,
                        detail: assessment.detail,
                    };
                    recovery.update_and_emit(&handle, ready_snap);
                    if let Ok(mut tx_slot) = recovery.wake_tx.lock() {
                        if recovery.generation.load(Ordering::SeqCst) == my_gen {
                            *tx_slot = None;
                        }
                    }
                    // Re-verify generation, configured URL, and non-Local-Mode state
                    // on the main thread right before navigating so a concurrent
                    // open_local_mode / URL change can never be overwritten.
                    let nav_recovery = Arc::clone(&recovery);
                    let nav_handle = handle.clone();
                    let nav_target = target_url.clone();
                    let _ = handle.run_on_main_thread(move || {
                        if nav_recovery.generation.load(Ordering::SeqCst) != my_gen {
                            return;
                        }
                        if configured_custom_url(&nav_handle).as_deref()
                            != Some(nav_target.as_str())
                        {
                            return;
                        }
                        if let Some(window) = nav_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                            if window
                                .url()
                                .ok()
                                .is_some_and(|u| core::is_local_index_page(u.as_str()))
                            {
                                return;
                            }
                            if let Ok(url) = nav_target.parse::<url::Url>() {
                                let same_url =
                                    window.url().ok().is_some_and(|current| current == url);
                                if same_url {
                                    let _ = window.reload();
                                } else {
                                    let _ = window.navigate(url);
                                }
                            }
                        }
                    });
                    break;
                }

                let delay = core::next_retry_delay(attempt);
                let waiting_snap = RecoverySnapshot {
                    active: true,
                    target_url: Some(target_url.clone()),
                    attempt,
                    probing: false,
                    next_retry_ms: delay.as_millis() as u64,
                    status_code: assessment.status_code,
                    failure_kind: assessment.failure_kind,
                    headline: assessment.headline,
                    detail: assessment.detail,
                };
                recovery.update_and_emit(&handle, waiting_snap);

                match rx.recv_timeout(delay) {
                    Ok(RecoveryCommand::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(RecoveryCommand::RetryNow) => {
                        attempt = 0;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        });
}

#[cfg(windows)]
fn handle_system_resume(app: AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };

    // Debounce back-to-back PBT_APMRESUMEAUTOMATIC / PBT_APMRESUMESUSPEND messages.
    if let Ok(mut last) = state.recovery.last_resume_at.lock() {
        let now = Instant::now();
        if last.is_some_and(|prev| now.duration_since(prev) < RESUME_DEBOUNCE) {
            return;
        }
        *last = Some(now);
    }

    let Some(custom_url) = configured_custom_url(&app) else {
        return;
    };

    let current_url = current_main_url(&app).unwrap_or_default();
    if core::is_local_index_page(&current_url) {
        return;
    }
    if core::is_local_fallback_page(&current_url) {
        let _ = wake_or_start_recovery(&app, custom_url);
        return;
    }

    // Currently showing a remote dashboard: verify both immediately and shortly
    // after wake (Modern Standby often resets Tailscale's WireGuard link 1-2s
    // after WM_POWERBROADCAST).
    let handle = app.clone();
    let _ = std::thread::Builder::new()
        .name("sonagi-widget-wake-check".to_string())
        .spawn(move || {
            let first = tauri::async_runtime::block_on(probe_url_health(&custom_url));
            if !probe_target_still_current(&handle, &custom_url, true) {
                return;
            }
            if !first.healthy {
                ensure_recovery_started(
                    &handle,
                    custom_url,
                    first,
                    Some(Duration::from_millis(core::INITIAL_RETRY_DELAY_MS)),
                );
                return;
            }

            // Also inspect the currently rendered DOM in case WebView2 landed on
            // Cloudflare Error 1033 or a built-in neterror page before or during sleep.
            let eval_handle = handle.clone();
            let eval_target = custom_url.clone();
            let _ = handle.run_on_main_thread(move || {
                if configured_custom_url(&eval_handle).as_deref() != Some(eval_target.as_str()) {
                    return;
                }
                if let Some(window) = eval_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                    if let Ok(url) = window.url() {
                        if !core::is_trusted_local_origin(url.as_str()) {
                            let _ = window.eval(DOM_ERROR_DETECTOR_JS);
                        }
                    }
                }
            });

            std::thread::sleep(RESUME_FOLLOWUP_DELAY);
            if !probe_target_still_current(&handle, &custom_url, false) {
                return;
            }
            let second = tauri::async_runtime::block_on(probe_url_health(&custom_url));
            if !probe_target_still_current(&handle, &custom_url, false) {
                return;
            }
            if !second.healthy {
                ensure_recovery_started(
                    &handle,
                    custom_url,
                    second,
                    Some(Duration::from_millis(core::INITIAL_RETRY_DELAY_MS)),
                );
            }
        });
}

fn resolve_state_path() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return core::state_path(Path::new(&appdata));
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    core::state_path(&base)
}

/// Primary monitor work area converted from Tauri's physical pixels to logical
/// pixels using the monitor scale factor. All clamping/placement math and
/// state.json coordinates use this single logical coordinate space.
fn primary_logical_work_area(app: &AppHandle) -> WorkArea {
    let monitor = app.primary_monitor().ok().flatten().or_else(|| {
        app.available_monitors()
            .ok()
            .and_then(|list| list.into_iter().next())
    });

    match monitor {
        Some(monitor) => {
            let work_area = monitor.work_area();
            let physical = WorkArea {
                x: work_area.position.x,
                y: work_area.position.y,
                width: work_area.size.width,
                height: work_area.size.height,
            };
            core::physical_work_area_to_logical(physical, monitor.scale_factor())
        }
        None => WorkArea {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        },
    }
}

fn navigate_or_reload_on_main(app: &AppHandle, target: String) {
    let main_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = main_handle.get_webview_window(MAIN_WINDOW_LABEL) {
            if let Ok(url) = target.parse::<url::Url>() {
                let same_url = window.url().ok().is_some_and(|current| current == url);
                if same_url {
                    let _ = window.reload();
                } else {
                    let _ = window.navigate(url);
                }
            }
        }
    });
}

fn persist_now(state: &AppState, runtime: &mut RuntimeState) {
    runtime.last_save = Instant::now();
    if let Err(err) = runtime.data.save_to_path(&state.state_path) {
        eprintln!("failed to persist widget state: {err}");
    }
}

fn maybe_save(runtime: &mut RuntimeState, state_path: &Path) {
    if runtime.last_save.elapsed() >= SAVE_DEBOUNCE {
        runtime.last_save = Instant::now();
        if let Err(err) = runtime.data.save_to_path(state_path) {
            eprintln!("failed to persist widget state: {err}");
        }
    }
}

fn apply_pinning(window: &WebviewWindow, pinned: bool, always_on_top: bool, locked: bool) {
    #[cfg(windows)]
    windows::set_flags(pinned, always_on_top, locked);
    #[cfg(not(windows))]
    let _ = pinned;

    let _ = window.set_resizable(!locked);
    let _ = window.set_always_on_top(always_on_top);

    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        windows::apply_z_order(hwnd.0 as isize, always_on_top);
    }
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "toggle-visibility" => toggle_visibility(app),
        "toggle-always-on-top" => toggle_always_on_top(app),
        "toggle-lock" => toggle_lock(app),
        "refresh" => refresh_widget(app),
        "reset-position" => reset_position(app),
        "open-local-mode" => {
            stop_recovery(app);
            navigate_or_reload_on_main(app, core::local_index_url().to_string());
        }
        "open-in-browser" => open_custom_url_in_browser(app),
        "open-startup-settings" => open_startup_settings(),
        "toggle-autostart" => toggle_autostart(app),
        "quit" => quit_app(app),
        _ => {}
    }
}

fn open_custom_url_in_browser(app: &AppHandle) {
    if let Some(valid) = configured_custom_url(app) {
        let _ = tauri_plugin_opener::open_url(&valid, None::<&str>);
    }
}

fn open_startup_settings() {
    #[cfg(windows)]
    if let Err(err) = windows::open_startup_apps_settings() {
        eprintln!("failed to open Windows startup settings: {err}");
    }
}

fn reset_position(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    let work_area = primary_logical_work_area(app);
    let bounds = core::default_bounds(work_area);
    let _ = window.set_size(LogicalSize::new(bounds.width as f64, bounds.height as f64));
    let _ = window.set_position(LogicalPosition::new(bounds.x as f64, bounds.y as f64));
    let _ = window.unminimize();
    let _ = window.show();

    if let Some(state) = app.try_state::<AppState>() {
        let data = match state.inner.lock() {
            Ok(mut runtime) => {
                runtime.data.x = Some(bounds.x);
                runtime.data.y = Some(bounds.y);
                runtime.data.width = bounds.width;
                runtime.data.height = bounds.height;
                persist_now(&state, &mut runtime);
                Some(runtime.data.clone())
            }
            Err(_) => None,
        };
        if let Some(data) = data {
            apply_pinning(
                &window,
                data.pinned_to_desktop,
                data.always_on_top,
                data.locked,
            );
        }
    }
}

fn toggle_visibility(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        return;
    }
    let _ = window.unminimize();
    let _ = window.show();
    let data = app
        .try_state::<AppState>()
        .and_then(|state| state.inner.lock().ok().map(|runtime| runtime.data.clone()));
    if let Some(data) = data {
        apply_pinning(
            &window,
            data.pinned_to_desktop,
            data.always_on_top,
            data.locked,
        );
    }
}

fn toggle_always_on_top(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let data = match state.inner.lock() {
        Ok(mut runtime) => {
            runtime.data.always_on_top = !runtime.data.always_on_top;
            let _ = runtime
                .always_on_top_item
                .set_checked(runtime.data.always_on_top);
            persist_now(&state, &mut runtime);
            runtime.data.clone()
        }
        Err(_) => return,
    };

    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        apply_pinning(
            &window,
            data.pinned_to_desktop,
            data.always_on_top,
            data.locked,
        );
        if data.always_on_top {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }
}

fn toggle_lock(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let data = match state.inner.lock() {
        Ok(mut runtime) => {
            runtime.data.locked = !runtime.data.locked;
            let _ = runtime.lock_item.set_checked(runtime.data.locked);
            persist_now(&state, &mut runtime);
            runtime.data.clone()
        }
        Err(_) => return,
    };

    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        apply_pinning(
            &window,
            data.pinned_to_desktop,
            data.always_on_top,
            data.locked,
        );
    }
}

fn toggle_autostart(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if !core::should_use_registry_autostart(state.is_packaged_msix) {
        open_startup_settings();
        return;
    }

    let next = match state.inner.lock() {
        Ok(runtime) => !runtime.data.autostart,
        Err(_) => return,
    };

    #[cfg(windows)]
    if let Err(err) = windows::set_autostart(next, state.exe_path.to_string_lossy().as_ref()) {
        eprintln!("autostart toggle failed: {err}");
        return;
    }
    #[cfg(not(windows))]
    let _ = &state.exe_path;

    if let Ok(mut runtime) = state.inner.lock() {
        runtime.data.autostart = next;
        if let Some(ref item) = runtime.autostart_item {
            let _ = item.set_checked(next);
        }
        persist_now(&state, &mut runtime);
    };
}

fn refresh_widget(app: &AppHandle) {
    let Some(custom_url) = configured_custom_url(app) else {
        stop_recovery(app);
        navigate_or_reload_on_main(app, core::local_index_url().to_string());
        return;
    };

    let current_url = current_main_url(app).unwrap_or_default();
    if core::is_local_index_page(&current_url) {
        stop_recovery(app);
        navigate_or_reload_on_main(app, core::local_index_url().to_string());
        return;
    }
    if core::is_local_fallback_page(&current_url) {
        let _ = wake_or_start_recovery(app, custom_url);
        return;
    }

    let handle = app.clone();
    std::thread::spawn(move || {
        let assessment = tauri::async_runtime::block_on(probe_url_health(&custom_url));
        if !probe_target_still_current(&handle, &custom_url, true) {
            return;
        }
        if assessment.healthy {
            stop_recovery(&handle);
            let nav_handle = handle.clone();
            let nav_target = custom_url.clone();
            let _ = handle.run_on_main_thread(move || {
                if !probe_target_still_current(&nav_handle, &nav_target, true) {
                    return;
                }
                if let Some(window) = nav_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                    if let Ok(url) = nav_target.parse::<url::Url>() {
                        let same_url = window.url().ok().is_some_and(|current| current == url);
                        if same_url {
                            let _ = window.reload();
                        } else {
                            let _ = window.navigate(url);
                        }
                    }
                }
            });
        } else {
            ensure_recovery_started(
                &handle,
                custom_url,
                assessment,
                Some(Duration::from_millis(core::INITIAL_RETRY_DELAY_MS)),
            );
        }
    });
}

fn sync_bounds(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
        return;
    };
    // Tauri reports outer_position()/inner_size() in physical pixels; normalize
    // through the window's current scale factor before persisting logical state.
    let scale_factor = window.scale_factor().unwrap_or(1.0);
    let position = window
        .outer_position()
        .ok()
        .map(|position| (position.x, position.y));
    let size = window
        .inner_size()
        .ok()
        .map(|size| (size.width, size.height));
    if let Ok(mut runtime) = state.inner.lock() {
        if let Some((x, y)) = position {
            runtime.data.x = Some(core::physical_to_logical_i32(x, scale_factor));
            runtime.data.y = Some(core::physical_to_logical_i32(y, scale_factor));
        }
        if let Some((width, height)) = size {
            let logical_width = core::physical_to_logical_u32(width, scale_factor);
            let logical_height = core::physical_to_logical_u32(height, scale_factor);
            if logical_width > 0 && logical_height > 0 {
                runtime.data.width = logical_width;
                runtime.data.height = logical_height;
            }
        }
        persist_now(&state, &mut runtime);
    };
}

fn quit_app(app: &AppHandle) {
    stop_recovery(app);
    sync_bounds(app);
    app.exit(0);
}

fn handle_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != MAIN_WINDOW_LABEL {
        return;
    }
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = window.hide();
        }
        WindowEvent::Moved(position) => {
            let scale_factor = window.scale_factor().unwrap_or(1.0);
            let logical_x = core::physical_to_logical_i32(position.x, scale_factor);
            let logical_y = core::physical_to_logical_i32(position.y, scale_factor);
            if let Some(state) = window.app_handle().try_state::<AppState>() {
                if let Ok(mut runtime) = state.inner.lock() {
                    runtime.data.x = Some(logical_x);
                    runtime.data.y = Some(logical_y);
                    maybe_save(&mut runtime, &state.state_path);
                }
            }
        }
        WindowEvent::ScaleFactorChanged {
            scale_factor,
            new_inner_size,
            ..
        } => {
            let logical_width = core::physical_to_logical_u32(new_inner_size.width, *scale_factor);
            let logical_height =
                core::physical_to_logical_u32(new_inner_size.height, *scale_factor);
            if logical_width == 0 || logical_height == 0 {
                return;
            }
            if let Some(state) = window.app_handle().try_state::<AppState>() {
                if let Ok(mut runtime) = state.inner.lock() {
                    runtime.data.width = logical_width;
                    runtime.data.height = logical_height;
                    maybe_save(&mut runtime, &state.state_path);
                }
            }
        }
        WindowEvent::Resized(size) => {
            if window.is_minimized().unwrap_or(false) {
                // Win+D defense (in addition to the subclass restore hook).
                let data = window
                    .app_handle()
                    .try_state::<AppState>()
                    .and_then(|state| state.inner.lock().ok().map(|runtime| runtime.data.clone()));
                let _ = window.unminimize();
                if let Some(data) = data {
                    if let Some(webview_window) =
                        window.app_handle().get_webview_window(MAIN_WINDOW_LABEL)
                    {
                        apply_pinning(
                            &webview_window,
                            data.pinned_to_desktop,
                            data.always_on_top,
                            data.locked,
                        );
                    }
                }
                return;
            }
            if size.width == 0 || size.height == 0 {
                return;
            }
            let scale_factor = window.scale_factor().unwrap_or(1.0);
            let logical_width = core::physical_to_logical_u32(size.width, scale_factor);
            let logical_height = core::physical_to_logical_u32(size.height, scale_factor);
            if logical_width == 0 || logical_height == 0 {
                return;
            }
            if let Some(state) = window.app_handle().try_state::<AppState>() {
                if let Ok(mut runtime) = state.inner.lock() {
                    runtime.data.width = logical_width;
                    runtime.data.height = logical_height;
                    maybe_save(&mut runtime, &state.state_path);
                }
            }
        }
        _ => {}
    }
}
