#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod windows;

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
    AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent, Wry,
};

const MAIN_WINDOW_LABEL: &str = "main";
const TRAY_ID: &str = "sonagi-widget-tray";
const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

struct AppState {
    inner: Mutex<RuntimeState>,
    state_path: PathBuf,
    exe_path: PathBuf,
}

struct RuntimeState {
    data: WidgetState,
    always_on_top_item: CheckMenuItem<Wry>,
    lock_item: CheckMenuItem<Wry>,
    autostart_item: CheckMenuItem<Wry>,
    last_save: Instant,
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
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

fn setup_app(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let state_path = resolve_state_path();
    let mut data = WidgetState::load_from_path(&state_path);
    let exe_path = std::env::current_exe().unwrap_or_default();

    let work_area = primary_logical_work_area(app.handle());
    let bounds = core::initial_bounds(&data, work_area);
    data.x = Some(bounds.x);
    data.y = Some(bounds.y);
    data.width = bounds.width;
    data.height = bounds.height;

    // Keep HKCU Run entry aligned with persisted state.
    #[cfg(windows)]
    if let Err(err) = windows::set_autostart(data.autostart, exe_path.to_string_lossy().as_ref()) {
        eprintln!("autostart sync failed: {err}");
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
    let open_lab_item =
        MenuItem::with_id(app, "open-lab", "브라우저에서 Lab 열기", true, None::<&str>)?;
    let autostart_item = CheckMenuItem::with_id(
        app,
        "toggle-autostart",
        "Windows 시작 시 자동 실행",
        true,
        data.autostart,
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_hide_item,
            &always_on_top_item,
            &lock_item,
            &refresh_item,
            &open_lab_item,
            &autostart_item,
            &separator,
            &quit_item,
        ],
    )?;

    app.manage(AppState {
        inner: Mutex::new(RuntimeState {
            data: data.clone(),
            always_on_top_item,
            lock_item,
            autostart_item,
            last_save: Instant::now(),
        }),
        state_path: state_path.clone(),
        exe_path: exe_path.clone(),
    });

    let online = lab_is_reachable();
    let initial_url = if online {
        WebviewUrl::External(core::LAB_WIDGET_URL.parse::<url::Url>()?)
    } else {
        WebviewUrl::App(PathBuf::from(core::FALLBACK_FILE))
    };

    let window = WebviewWindowBuilder::new(app, MAIN_WINDOW_LABEL, initial_url)
        .title("SONAGI 위젯")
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
        .on_navigation(|url| match core::navigation_decision(url.as_str()) {
            NavigationDecision::Allow => true,
            NavigationDecision::OpenExternal => {
                let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
                false
            }
            NavigationDecision::Deny => false,
        })
        .on_new_window(|url, _features| {
            // target="_blank" links (including "전체 열기" -> lab.sonagi.space)
            // must go to the system browser; never spawn a second Tauri window.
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
        .tooltip("SONAGI 데스크톱 위젯")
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

/// Quick TCP probe to `lab.sonagi.space:443`, bounded by a 1.2s wall clock.
fn lab_is_reachable() -> bool {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let reachable = match ("lab.sonagi.space", 443u16).to_socket_addrs() {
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

fn apply_pinning(window: &tauri::WebviewWindow, pinned: bool, always_on_top: bool, locked: bool) {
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
        "open-lab" => {
            let _ = tauri_plugin_opener::open_url(core::LAB_HOME_URL, None::<&str>);
        }
        "toggle-autostart" => toggle_autostart(app),
        "quit" => quit_app(app),
        _ => {}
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
        let _ = runtime.autostart_item.set_checked(next);
        persist_now(&state, &mut runtime);
    };
}

fn refresh_widget(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        let online = lab_is_reachable();
        let main_handle = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if let Some(window) = main_handle.get_webview_window(MAIN_WINDOW_LABEL) {
                let target = if online {
                    core::LAB_WIDGET_URL
                } else {
                    core::fallback_url()
                };
                if let Ok(url) = target.parse::<url::Url>() {
                    let _ = window.navigate(url);
                }
            }
        });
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
