#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod windows;

use serde::Serialize;
use sonagi_desktop_widget::core::{self, NavigationDecision, WidgetState, WorkArea};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, RunEvent, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent, Wry,
};

const MAIN_WINDOW_LABEL: &str = "main";
const TRAY_ID: &str = "sonagi-widget-tray";
const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

struct AppState {
    inner: Mutex<RuntimeState>,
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
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_widget_config,
            set_dashboard_url,
            open_local_mode,
            retry_dashboard_url,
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
async fn set_dashboard_url(
    app: AppHandle,
    window: WebviewWindow,
    url: String,
) -> Result<ConnectOutcome, String> {
    require_trusted_local_origin(&window)?;
    let normalized = core::validate_dashboard_url(&url).map_err(str::to_string)?;

    if let Some(state) = app.try_state::<AppState>() {
        let mut runtime = state
            .inner
            .lock()
            .map_err(|_| "앱 상태 잠금에 실패했습니다.".to_string())?;
        runtime.data.custom_url = Some(normalized.clone());
        let _ = runtime.open_in_browser_item.set_enabled(true);
        persist_now(&state, &mut runtime);
    }

    let probe_url = normalized.clone();
    let reachable = tauri::async_runtime::spawn_blocking(move || url_is_reachable(&probe_url))
        .await
        .map_err(|err| format!("연결 확인 중 오류가 발생했습니다: {err}"))?;

    let target = core::startup_target_url(Some(&normalized), reachable);
    navigate_on_main(&app, target);

    Ok(ConnectOutcome {
        url: normalized,
        reachable,
    })
}

#[tauri::command]
fn open_local_mode(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    require_trusted_local_origin(&window)?;
    navigate_on_main(&app, core::local_index_url().to_string());
    Ok(())
}

#[tauri::command]
async fn retry_dashboard_url(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<ConnectOutcome, String> {
    require_trusted_local_origin(&window)?;
    let saved_url = app
        .try_state::<AppState>()
        .and_then(|state| {
            state
                .inner
                .lock()
                .ok()
                .and_then(|runtime| runtime.data.custom_url.clone())
        })
        .and_then(|raw| core::validate_dashboard_url(&raw).ok());

    let Some(normalized) = saved_url else {
        navigate_on_main(&app, core::local_index_url().to_string());
        return Err("저장된 대시보드 URL이 없습니다.".to_string());
    };

    let probe_url = normalized.clone();
    let reachable = tauri::async_runtime::spawn_blocking(move || url_is_reachable(&probe_url))
        .await
        .map_err(|err| format!("연결 확인 중 오류가 발생했습니다: {err}"))?;

    if reachable {
        navigate_on_main(&app, normalized.clone());
    }

    Ok(ConnectOutcome {
        url: normalized,
        reachable,
    })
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
        if let Err(err) = windows::set_autostart(data.autostart, exe_path.to_string_lossy().as_ref())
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

    app.manage(AppState {
        inner: Mutex::new(RuntimeState {
            data: data.clone(),
            always_on_top_item,
            lock_item,
            open_in_browser_item,
            autostart_item,
            last_save: Instant::now(),
        }),
        state_path: state_path.clone(),
        exe_path,
        is_packaged_msix: packaged,
    });

    // Default to bundled local widget mode when no custom URL is configured,
    // making zero outbound network requests on first launch.
    let initial_url = match data.custom_url.as_deref() {
        Some(url) => {
            if url_is_reachable(url) {
                WebviewUrl::External(url.parse::<url::Url>()?)
            } else {
                WebviewUrl::App(PathBuf::from(core::FALLBACK_FILE))
            }
        }
        None => WebviewUrl::App(PathBuf::from(core::INDEX_FILE)),
    };

    let nav_app = app.handle().clone();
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
            let custom_url = nav_app.try_state::<AppState>().and_then(|state| {
                state
                    .inner
                    .lock()
                    .ok()
                    .and_then(|runtime| runtime.data.custom_url.clone())
            });
            match core::navigation_decision_with_custom_url(url.as_str(), custom_url.as_deref()) {
                NavigationDecision::Allow => true,
                NavigationDecision::OpenExternal => {
                    let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
                    false
                }
                NavigationDecision::Deny => false,
            }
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

    Ok(())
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

/// Quick TCP probe to a validated HTTPS URL's host:port, bounded by a 1.2s wall clock.
fn url_is_reachable(raw: &str) -> bool {
    let Some((host, port)) = core::url_socket_target(raw) else {
        return false;
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let reachable = match (host.as_str(), port).to_socket_addrs() {
            Ok(addresses) => addresses
                .into_iter()
                .any(|addr| TcpStream::connect_timeout(&addr, Duration::from_millis(800)).is_ok()),
            Err(_) => false,
        };
        let _ = tx.send(reachable);
    });
    rx.recv_timeout(Duration::from_millis(1200))
        .unwrap_or(false)
}

fn navigate_on_main(app: &AppHandle, target: String) {
    let main_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = main_handle.get_webview_window(MAIN_WINDOW_LABEL) {
            if let Ok(url) = target.parse::<url::Url>() {
                let _ = window.navigate(url);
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
        "open-local-mode" => navigate_on_main(app, core::local_index_url().to_string()),
        "open-in-browser" => open_custom_url_in_browser(app),
        "open-startup-settings" => open_startup_settings(),
        "toggle-autostart" => toggle_autostart(app),
        "quit" => quit_app(app),
        _ => {}
    }
}

fn open_custom_url_in_browser(app: &AppHandle) {
    let url = app.try_state::<AppState>().and_then(|state| {
        state
            .inner
            .lock()
            .ok()
            .and_then(|runtime| runtime.data.custom_url.clone())
    });
    if let Some(raw) = url {
        if let Ok(valid) = core::validate_dashboard_url(&raw) {
            let _ = tauri_plugin_opener::open_url(&valid, None::<&str>);
        }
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
    let saved_url = app.try_state::<AppState>().and_then(|state| {
        state
            .inner
            .lock()
            .ok()
            .and_then(|runtime| runtime.data.custom_url.clone())
    });
    let Some(custom_url) = saved_url else {
        navigate_on_main(app, core::local_index_url().to_string());
        return;
    };

    let handle = app.clone();
    std::thread::spawn(move || {
        let online = url_is_reachable(&custom_url);
        let target = core::startup_target_url(Some(&custom_url), online);
        navigate_on_main(&handle, target);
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
