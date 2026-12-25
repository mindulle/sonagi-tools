//! Pure, platform-independent logic for the SONAGI desktop widget.
//!
//! Kept free of Tauri and Win32 dependencies so `cargo test --lib` can run
//! quickly on any host.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use url::Url;

pub const LAB_HOST: &str = "lab.sonagi.space";
pub const LAB_HOME_URL: &str = "https://lab.sonagi.space/";
pub const LAB_WIDGET_URL: &str = "https://lab.sonagi.space/?widget=1";
pub const FALLBACK_FILE: &str = "fallback.html";

pub const STATE_DIR_NAME: &str = "SonagiDesktopWidget";
pub const STATE_FILE_NAME: &str = "state.json";

pub const WINDOW_MIN_WIDTH: u32 = 340;
pub const WINDOW_MIN_HEIGHT: u32 = 480;
pub const WINDOW_DEFAULT_WIDTH: u32 = 400;
pub const WINDOW_DEFAULT_HEIGHT: u32 = 760;
pub const EDGE_MARGIN: i32 = 24;

/// Registry subkey under `HKEY_CURRENT_USER`.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE_NAME: &str = "SonagiDesktopWidget";

/// Local fallback page URL served by the Tauri asset protocol.
pub fn fallback_url() -> &'static str {
    if cfg!(windows) {
        "http://tauri.localhost/fallback.html"
    } else {
        "tauri://localhost/fallback.html"
    }
}

/// Persisted widget state stored in `%APPDATA%/SonagiDesktopWidget/state.json`.
/// Coordinates and dimensions are stored in logical pixels (DPI-independent).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetState {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: u32,
    pub height: u32,
    pub pinned_to_desktop: bool,
    pub always_on_top: bool,
    pub locked: bool,
    pub autostart: bool,
}

impl Default for WidgetState {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: WINDOW_DEFAULT_WIDTH,
            height: WINDOW_DEFAULT_HEIGHT,
            pinned_to_desktop: true,
            always_on_top: false,
            locked: false,
            autostart: false,
        }
    }
}

impl WidgetState {
    /// Load state from disk. Missing or corrupted files fall back to defaults.
    pub fn load_from_path(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    /// Persist state atomically (temp file + rename).
    pub fn save_to_path(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, json)?;
        if fs::rename(&temp, path).is_err() {
            let _ = fs::remove_file(&temp);
            return Err(io::Error::other("failed to replace state file"));
        }
        Ok(())
    }
}

/// `%APPDATA%` base directory -> `%APPDATA%/SonagiDesktopWidget/state.json`.
pub fn state_path(appdata: &Path) -> PathBuf {
    appdata.join(STATE_DIR_NAME).join(STATE_FILE_NAME)
}

/// Monitor work area in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Window rectangle in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Guard against invalid/zero DPI values coming from the OS.
pub fn normalized_scale_factor(scale_factor: f64) -> f64 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

/// Convert a physical pixel coordinate to logical pixels (DPI-aware).
pub fn physical_to_logical_i32(physical: i32, scale_factor: f64) -> i32 {
    let scale = normalized_scale_factor(scale_factor);
    (physical as f64 / scale).round() as i32
}

/// Convert a physical pixel length to logical pixels (DPI-aware).
pub fn physical_to_logical_u32(physical: u32, scale_factor: f64) -> u32 {
    let scale = normalized_scale_factor(scale_factor);
    (physical as f64 / scale).round().max(0.0) as u32
}

/// Convert a logical pixel coordinate to physical pixels (DPI-aware).
pub fn logical_to_physical_i32(logical: i32, scale_factor: f64) -> i32 {
    let scale = normalized_scale_factor(scale_factor);
    (logical as f64 * scale).round() as i32
}

/// Convert a logical pixel length to physical pixels (DPI-aware).
pub fn logical_to_physical_u32(logical: u32, scale_factor: f64) -> u32 {
    let scale = normalized_scale_factor(scale_factor);
    (logical as f64 * scale).round().max(0.0) as u32
}

/// Convert Tauri's physical monitor work area into logical pixels so it can be
/// compared/clamped against logical window sizes and positions.
pub fn physical_work_area_to_logical(physical: WorkArea, scale_factor: f64) -> WorkArea {
    WorkArea {
        x: physical_to_logical_i32(physical.x, scale_factor),
        y: physical_to_logical_i32(physical.y, scale_factor),
        width: physical_to_logical_u32(physical.width, scale_factor).max(1),
        height: physical_to_logical_u32(physical.height, scale_factor).max(1),
    }
}

/// Clamp window size (min 340x480, max work area) and position onto work area.
pub fn clamp_bounds(bounds: WindowBounds, work: WorkArea) -> WindowBounds {
    let max_width = work.width.max(1);
    let max_height = work.height.max(1);
    let min_width = WINDOW_MIN_WIDTH.min(max_width);
    let min_height = WINDOW_MIN_HEIGHT.min(max_height);

    let width = bounds.width.clamp(min_width, max_width);
    let height = bounds.height.clamp(min_height, max_height);

    let max_x = work
        .x
        .saturating_add((max_width - width).min(i32::MAX as u32) as i32);
    let max_y = work
        .y
        .saturating_add((max_height - height).min(i32::MAX as u32) as i32);

    let x = bounds.x.clamp(work.x, max_x);
    let y = bounds.y.clamp(work.y, max_y);

    WindowBounds {
        x,
        y,
        width,
        height,
    }
}

/// Default 400x760 placement: top-right of the primary work area, 24px margin.
pub fn default_bounds(work: WorkArea) -> WindowBounds {
    let desired_x = work
        .x
        .saturating_add(work.width.min(i32::MAX as u32) as i32)
        .saturating_sub(WINDOW_DEFAULT_WIDTH as i32)
        .saturating_sub(EDGE_MARGIN);
    let desired_y = work.y.saturating_add(EDGE_MARGIN);
    clamp_bounds(
        WindowBounds {
            x: desired_x,
            y: desired_y,
            width: WINDOW_DEFAULT_WIDTH,
            height: WINDOW_DEFAULT_HEIGHT,
        },
        work,
    )
}

/// Compute initial bounds from persisted state: use saved x/y if present (clamped),
/// otherwise place top-right with the configured size.
pub fn initial_bounds(state: &WidgetState, work: WorkArea) -> WindowBounds {
    match (state.x, state.y) {
        (Some(x), Some(y)) => clamp_bounds(
            WindowBounds {
                x,
                y,
                width: state.width,
                height: state.height,
            },
            work,
        ),
        _ => {
            let normalized = clamp_bounds(
                WindowBounds {
                    x: work.x,
                    y: work.y,
                    width: state.width,
                    height: state.height,
                },
                work,
            );
            let desired_x = work
                .x
                .saturating_add(work.width.min(i32::MAX as u32) as i32)
                .saturating_sub(normalized.width as i32)
                .saturating_sub(EDGE_MARGIN);
            let desired_y = work.y.saturating_add(EDGE_MARGIN);
            clamp_bounds(
                WindowBounds {
                    x: desired_x,
                    y: desired_y,
                    width: normalized.width,
                    height: normalized.height,
                },
                work,
            )
        }
    }
}

/// What the WebView should do with a navigation target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationDecision {
    /// Keep inside the widget WebView (lab origin or local fallback).
    Allow,
    /// Hand off to the system default browser.
    OpenExternal,
    /// Refuse entirely.
    Deny,
}

/// Allowlist guard for WebView navigation.
///
/// Only HTTPS `lab.sonagi.space` and the bundled local fallback page may load
/// inside the WebView. Other HTTPS origins open in the system browser; HTTP,
/// `javascript:`, `file:`, and malformed URLs are always denied.
pub fn navigation_decision(raw: &str) -> NavigationDecision {
    match Url::parse(raw) {
        Ok(url) => {
            if is_lab_url(&url) || is_local_fallback_url(&url) {
                NavigationDecision::Allow
            } else if url.scheme() == "https" {
                NavigationDecision::OpenExternal
            } else {
                NavigationDecision::Deny
            }
        }
        Err(_) => NavigationDecision::Deny,
    }
}

pub fn is_allowed_in_app(raw: &str) -> bool {
    navigation_decision(raw) == NavigationDecision::Allow
}

pub fn should_open_external(raw: &str) -> bool {
    navigation_decision(raw) == NavigationDecision::OpenExternal
}

/// Decide whether a `target="_blank"` / `window.open` request should be handed
/// to the system default browser via `tauri-plugin-opener`.
///
/// This is intentionally broader than the in-app allowlist: any absolute
/// `http://` or `https://` URL with a host opens externally (including links
/// back to `https://lab.sonagi.space/`). Non-web schemes (`javascript:`,
/// `file:`, `data:`, `mailto:`, ...) and the local Tauri asset origin are
/// rejected.
pub fn should_open_new_window_external(raw: &str) -> bool {
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    let web_scheme = matches!(url.scheme(), "http" | "https");
    let remote_host = url
        .host_str()
        .is_some_and(|host| !host.is_empty() && host != "tauri.localhost");
    web_scheme && remote_host
}

fn is_lab_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(LAB_HOST)
        && url.port().is_none_or(|port| port == 443)
        && url.username().is_empty()
        && url.password().is_none()
}

fn is_local_fallback_url(url: &Url) -> bool {
    let path = url.path();
    let path_ok = path == "/" || path == "/fallback.html" || path == "/fallback";
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost") && path_ok,
        "http" | "https" => {
            url.host_str() == Some("tauri.localhost") && url.port().is_none() && path_ok
        }
        _ => false,
    }
}

/// Format the `HKCU\...\Run` value: the executable path wrapped in quotes.
pub fn startup_command(exe_path: &Path) -> String {
    let exe = exe_path.to_string_lossy().replace('"', "");
    format!("\"{exe}\"")
}

/// Encode a Rust string as UTF-16 with a trailing NUL (`0u16`) for Win32
/// `REG_SZ` APIs. `cbData` for `RegSetValueExW` must include this terminator.
pub fn to_wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn sample_work_area() -> WorkArea {
        WorkArea {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        }
    }

    #[test]
    fn defaults_match_specification() {
        let state = WidgetState::default();
        assert_eq!(state.width, 400);
        assert_eq!(state.height, 760);
        assert_eq!(state.x, None);
        assert_eq!(state.y, None);
        assert!(state.pinned_to_desktop);
        assert!(!state.always_on_top);
        assert!(!state.locked);
        assert!(!state.autostart);
    }

    #[test]
    fn config_serialization_round_trips() {
        let state = WidgetState {
            x: Some(120),
            y: Some(64),
            width: 440,
            height: 820,
            pinned_to_desktop: true,
            always_on_top: true,
            locked: true,
            autostart: true,
        };
        let json = serde_json::to_string(&state).expect("serialize state");
        assert!(json.contains("\"pinned_to_desktop\":true"));
        assert!(json.contains("\"always_on_top\":true"));
        assert!(json.contains("\"locked\":true"));
        assert!(json.contains("\"autostart\":true"));
        let parsed: WidgetState = serde_json::from_str(&json).expect("deserialize state");
        assert_eq!(parsed, state);
    }

    #[test]
    fn partial_or_missing_fields_use_defaults() {
        let parsed: WidgetState = serde_json::from_str("{}").expect("empty object defaults");
        assert_eq!(parsed, WidgetState::default());

        let partial: WidgetState =
            serde_json::from_str(r#"{"locked":true,"width":420}"#).expect("partial fields");
        assert!(partial.locked);
        assert_eq!(partial.width, 420);
        assert_eq!(partial.height, WINDOW_DEFAULT_HEIGHT);
        assert!(partial.pinned_to_desktop);
    }

    #[test]
    fn state_path_is_under_appdata_dir() {
        let path = state_path(Path::new(r"C:\Users\owner\AppData\Roaming"));
        assert!(
            path.ends_with("SonagiDesktopWidget/state.json")
                || path.ends_with(r"SonagiDesktopWidget\state.json")
        );
        assert_eq!(
            path,
            Path::new(r"C:\Users\owner\AppData\Roaming")
                .join("SonagiDesktopWidget")
                .join("state.json")
        );
    }

    #[test]
    fn state_file_load_and_save() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sonagi-widget-test-{unique}"));
        let path = state_path(&dir);

        // Missing file -> defaults.
        assert_eq!(WidgetState::load_from_path(&path), WidgetState::default());

        let state = WidgetState {
            x: Some(10),
            y: Some(20),
            width: 410,
            height: 770,
            pinned_to_desktop: true,
            always_on_top: false,
            locked: true,
            autostart: false,
        };
        state.save_to_path(&path).expect("save state");
        assert_eq!(WidgetState::load_from_path(&path), state);

        // Corrupt file -> defaults.
        fs::write(&path, "{not json").expect("write corrupt");
        assert_eq!(WidgetState::load_from_path(&path), WidgetState::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_bounds_sit_top_right_with_margin() {
        let work = sample_work_area();
        let bounds = default_bounds(work);
        assert_eq!(bounds.width, 400);
        assert_eq!(bounds.height, 760);
        assert_eq!(bounds.x, 1920 - 400 - 24);
        assert_eq!(bounds.y, 24);
    }

    #[test]
    fn clamp_bounds_keeps_window_inside_work_area() {
        let work = sample_work_area();

        // Off-screen bottom-right.
        let clamped = clamp_bounds(
            WindowBounds {
                x: 2500,
                y: 2000,
                width: 400,
                height: 760,
            },
            work,
        );
        assert_eq!(
            clamped,
            WindowBounds {
                x: 1520,
                y: 280,
                width: 400,
                height: 760,
            }
        );

        // Off-screen top-left (negative coordinates) and too small.
        let clamped = clamp_bounds(
            WindowBounds {
                x: -300,
                y: -200,
                width: 200,
                height: 100,
            },
            work,
        );
        assert_eq!(
            clamped,
            WindowBounds {
                x: 0,
                y: 0,
                width: 340,
                height: 480,
            }
        );
    }

    #[test]
    fn clamp_bounds_handles_secondary_monitor_offsets() {
        let work = WorkArea {
            x: 1920,
            y: -200,
            width: 1280,
            height: 1024,
        };
        let bounds = default_bounds(work);
        assert_eq!(bounds.x, 1920 + 1280 - 400 - 24);
        assert_eq!(bounds.y, -176);

        let clamped = clamp_bounds(
            WindowBounds {
                x: 0,
                y: 0,
                width: 3000,
                height: 2000,
            },
            work,
        );
        assert_eq!(
            clamped,
            WindowBounds {
                x: 1920,
                y: -200,
                width: 1280,
                height: 1024,
            }
        );
    }

    #[test]
    fn clamp_bounds_on_small_monitor_shrinks_to_work_area() {
        let work = WorkArea {
            x: 0,
            y: 0,
            width: 320,
            height: 420,
        };
        let bounds = default_bounds(work);
        assert_eq!(bounds.width, 320);
        assert_eq!(bounds.height, 420);
        assert_eq!(bounds.x, 0);
        assert_eq!(bounds.y, 0);
    }

    #[test]
    fn initial_bounds_use_persisted_position_when_present() {
        let work = sample_work_area();
        let state = WidgetState {
            x: Some(100),
            y: Some(50),
            width: 420,
            height: 780,
            ..WidgetState::default()
        };
        let bounds = initial_bounds(&state, work);
        assert_eq!(
            bounds,
            WindowBounds {
                x: 100,
                y: 50,
                width: 420,
                height: 780,
            }
        );
    }

    #[test]
    fn initial_bounds_place_top_right_when_unset() {
        let work = sample_work_area();
        let state = WidgetState::default();
        assert_eq!(initial_bounds(&state, work), default_bounds(work));

        // Persisted off-screen position is pulled back into the work area.
        let offscreen = WidgetState {
            x: Some(9000),
            y: Some(9000),
            width: 400,
            height: 760,
            ..WidgetState::default()
        };
        let bounds = initial_bounds(&offscreen, work);
        assert_eq!(bounds.x, 1520);
        assert_eq!(bounds.y, 280);
    }

    #[test]
    fn url_allowlist_accepts_lab_and_rejects_untrusted() {
        assert!(is_allowed_in_app(LAB_WIDGET_URL));
        assert!(is_allowed_in_app("https://lab.sonagi.space/"));
        assert!(is_allowed_in_app(
            "https://lab.sonagi.space/widgets/fava?x=1"
        ));
        assert!(is_allowed_in_app("https://lab.sonagi.space:443/?widget=1"));

        assert!(!is_allowed_in_app("http://lab.sonagi.space/?widget=1"));
        assert!(!is_allowed_in_app("javascript:alert(1)"));
        assert!(!is_allowed_in_app("data:text/html,<h1>x</h1>"));
        assert!(!is_allowed_in_app("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_allowed_in_app("https://evil.example/?widget=1"));
        assert!(!is_allowed_in_app("https://lab.sonagi.space.evil.example/"));
        assert!(!is_allowed_in_app("https://lab.sonagi.space@evil.example/"));
        assert!(!is_allowed_in_app("https://lab.sonagi.space:8443/"));
        assert!(!is_allowed_in_app("not a url"));
    }

    #[test]
    fn url_allowlist_accepts_local_fallback_page() {
        assert!(is_allowed_in_app("http://tauri.localhost/fallback.html"));
        assert!(is_allowed_in_app("https://tauri.localhost/fallback.html"));
        assert!(is_allowed_in_app("tauri://localhost/fallback.html"));
        assert!(is_allowed_in_app("http://tauri.localhost/"));
        assert!(is_allowed_in_app(fallback_url()));

        assert!(!is_allowed_in_app(
            "https://tauri.localhost.evil.example/fallback.html"
        ));
        assert!(!is_allowed_in_app(
            "http://tauri.localhost:8080/fallback.html"
        ));
        assert!(!is_allowed_in_app(
            "tauri://localhost.evil.example/fallback.html"
        ));
    }

    #[test]
    fn navigation_decision_opens_external_https_in_browser() {
        assert_eq!(
            navigation_decision("https://fava.lab.sonagi.space/"),
            NavigationDecision::OpenExternal
        );
        assert_eq!(
            navigation_decision("https://wiki.lab.sonagi.space/page"),
            NavigationDecision::OpenExternal
        );
        assert_eq!(
            navigation_decision(LAB_WIDGET_URL),
            NavigationDecision::Allow
        );
        assert_eq!(
            navigation_decision("http://lab.sonagi.space/?widget=1"),
            NavigationDecision::Deny
        );
        assert_eq!(
            navigation_decision("javascript:alert(1)"),
            NavigationDecision::Deny
        );
    }

    #[test]
    fn startup_command_quotes_executable_path() {
        let path = Path::new(
            r"C:\Users\owner\AppData\Local\SonagiDesktop Widget\sonagi-desktop-widget.exe",
        );
        assert_eq!(
            startup_command(path),
            r#""C:\Users\owner\AppData\Local\SonagiDesktop Widget\sonagi-desktop-widget.exe""#
        );
        assert_eq!(
            startup_command(Path::new("C:/Tools/sonagi.exe")),
            r#""C:/Tools/sonagi.exe""#
        );
    }

    #[test]
    fn wide_encoding_is_nul_terminated_and_counted_in_byte_length() {
        for text in [
            "",
            "abc",
            r"C:\Users\owner\AppData\Local\Sonagi Desktop Widget\sonagi-desktop-widget.exe",
            "소나기 데스크톱 위젯",
        ] {
            let chars = text.chars().count();
            let wide = to_wide_null(text);

            assert_eq!(wide.last(), Some(&0), "buffer must end with NUL");
            assert_eq!(wide.len(), chars + 1, "UTF-16 code units plus NUL");
            assert_eq!(
                wide.len() * 2,
                (chars + 1) * 2,
                "REG_SZ cbData must include the trailing NUL"
            );
            assert_eq!(
                String::from_utf16(&wide[..wide.len() - 1]).expect("valid UTF-16"),
                text
            );
        }

        // The exact command written to HKCU\...\Run by set_autostart().
        let command = startup_command(Path::new(r"C:\Program Files\Sonagi\widget.exe"));
        let wide = to_wide_null(&command);
        assert_eq!(wide.last(), Some(&0));
        assert_eq!(wide.len() * 2, (command.chars().count() + 1) * 2);
    }

    #[test]
    fn new_window_external_decision_allows_web_urls_and_rejects_other_schemes() {
        // target="_blank" links must open in the system browser, even for Lab itself.
        for allowed in [
            LAB_HOME_URL,
            LAB_WIDGET_URL,
            "https://fava.lab.sonagi.space/",
            "https://wiki.lab.sonagi.space/page",
            "http://example.com/path?q=1",
            "https://sub.example.org:8443/",
        ] {
            assert!(
                should_open_new_window_external(allowed),
                "{allowed} should open externally"
            );
        }

        for rejected in [
            "",
            "not a url",
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "file:///C:/Windows/win.ini",
            "data:text/html,<h1>x</h1>",
            "mailto:owner@example.com",
            "ftp://example.com/file",
            "tauri://localhost/fallback.html",
            "http://tauri.localhost/fallback.html",
            "https://tauri.localhost/fallback.html",
            "about:blank",
        ] {
            assert!(
                !should_open_new_window_external(rejected),
                "{rejected} must not open externally"
            );
        }
    }

    #[test]
    fn dpi_scale_conversions_are_consistent_for_non_unity_scales() {
        for (scale, physical_width, physical_height, physical_x, physical_y) in [
            (1.25_f64, 2400_u32, 1300_u32, 0_i32, 0_i32),
            (1.5, 2880, 1560, 0, 0),
            (2.0, 3840, 2080, 0, 0),
        ] {
            let physical = WorkArea {
                x: physical_x,
                y: physical_y,
                width: physical_width,
                height: physical_height,
            };
            let logical = physical_work_area_to_logical(physical, scale);
            assert_eq!(
                logical,
                WorkArea {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1040,
                },
                "scale {scale} work area"
            );

            let bounds = default_bounds(logical);
            assert_eq!(bounds.width, WINDOW_DEFAULT_WIDTH);
            assert_eq!(bounds.height, WINDOW_DEFAULT_HEIGHT);
            assert_eq!(bounds.x, 1920 - 400 - 24);
            assert_eq!(bounds.y, 24);

            // Logical state maps cleanly back to physical Tauri pixels.
            assert_eq!(
                logical_to_physical_u32(bounds.width, scale),
                (WINDOW_DEFAULT_WIDTH as f64 * scale).round() as u32
            );
            assert_eq!(
                logical_to_physical_u32(bounds.height, scale),
                (WINDOW_DEFAULT_HEIGHT as f64 * scale).round() as u32
            );
            assert_eq!(
                physical_to_logical_u32(logical_to_physical_u32(400, scale), scale),
                400
            );
            assert_eq!(
                physical_to_logical_i32(logical_to_physical_i32(bounds.x, scale), scale),
                bounds.x
            );
        }

        assert_eq!(physical_to_logical_u32(500, 1.25), 400);
        assert_eq!(physical_to_logical_u32(600, 1.5), 400);
        assert_eq!(physical_to_logical_u32(800, 2.0), 400);
        assert_eq!(physical_to_logical_i32(1390, 1.25), 1112);
        assert_eq!(physical_to_logical_i32(2244, 1.5), 1496);
        assert_eq!(physical_to_logical_i32(2992, 2.0), 1496);
        assert_eq!(logical_to_physical_u32(400, 1.25), 500);
        assert_eq!(logical_to_physical_u32(400, 1.5), 600);
        assert_eq!(logical_to_physical_u32(400, 2.0), 800);
        // Invalid scales fall back to 1.0 instead of producing NaN/zero.
        assert_eq!(physical_to_logical_u32(400, 0.0), 400);
        assert_eq!(physical_to_logical_u32(400, f64::NAN), 400);
    }

    #[test]
    fn dpi_scaled_work_area_clamps_logical_bounds_on_all_scales() {
        for scale in [1.25_f64, 1.5, 2.0] {
            // Physical secondary-left work area corresponding to 1920x1040 logical.
            let physical = WorkArea {
                x: (-1920.0 * scale).round() as i32,
                y: 0,
                width: (1920.0 * scale).round() as u32,
                height: (1040.0 * scale).round() as u32,
            };
            let work = physical_work_area_to_logical(physical, scale);
            assert_eq!(
                work,
                WorkArea {
                    x: -1920,
                    y: 0,
                    width: 1920,
                    height: 1040,
                }
            );

            // Oversized/off-screen persisted logical bounds are clamped onto
            // this work area (and never mixed with physical pixels).
            let clamped = clamp_bounds(
                WindowBounds {
                    x: 9000,
                    y: -500,
                    width: 5000,
                    height: 2000,
                },
                work,
            );
            assert_eq!(
                clamped,
                WindowBounds {
                    x: -1920,
                    y: 0,
                    width: 1920,
                    height: 1040,
                }
            );

            let initial = initial_bounds(
                &WidgetState {
                    x: Some(9000),
                    y: Some(-500),
                    ..WidgetState::default()
                },
                work,
            );
            assert_eq!(
                initial,
                WindowBounds {
                    x: -1920 + 1920 - 400,
                    y: 0,
                    width: 400,
                    height: 760,
                }
            );
        }

        // A 200%-scaled 640x840 physical work area is only 320x420 logical,
        // smaller than the logical minimums, so bounds shrink to the monitor.
        let small = physical_work_area_to_logical(
            WorkArea {
                x: 0,
                y: 0,
                width: 640,
                height: 840,
            },
            2.0,
        );
        assert_eq!(
            small,
            WorkArea {
                x: 0,
                y: 0,
                width: 320,
                height: 420,
            }
        );
        let bounds = default_bounds(small);
        assert_eq!(
            bounds,
            WindowBounds {
                x: 0,
                y: 0,
                width: 320,
                height: 420,
            }
        );
    }
}
