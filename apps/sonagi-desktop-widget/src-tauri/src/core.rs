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

/// Monitor work area in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Window rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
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
}
