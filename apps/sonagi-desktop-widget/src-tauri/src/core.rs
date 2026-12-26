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
pub const INDEX_FILE: &str = "index.html";
pub const FALLBACK_FILE: &str = "fallback.html";

pub const STATE_DIR_NAME: &str = "SonagiDesktopWidget";
pub const STATE_FILE_NAME: &str = "state.json";

pub const WINDOW_MIN_WIDTH: u32 = 340;
pub const WINDOW_MIN_HEIGHT: u32 = 480;
pub const WINDOW_DEFAULT_WIDTH: u32 = 400;
pub const WINDOW_DEFAULT_HEIGHT: u32 = 760;
pub const EDGE_MARGIN: i32 = 24;

/// Registry subkey under `HKEY_CURRENT_USER` (unpackaged builds only).
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE_NAME: &str = "SonagiDesktopWidget";

/// Windows Settings URI for managing MSIX `<desktop:StartupTask>` entries.
pub const STARTUP_APPS_SETTINGS_URI: &str = "ms-settings:startupapps";

/// Win32 status codes returned by `GetCurrentPackageFullName`.
pub const WIN32_ERROR_SUCCESS: u32 = 0;
pub const WIN32_ERROR_INSUFFICIENT_BUFFER: u32 = 122;
pub const WIN32_APPMODEL_ERROR_NO_PACKAGE: u32 = 15700;

/// Built-in local widget page URL served by the Tauri asset protocol.
pub fn local_index_url() -> &'static str {
    if cfg!(windows) {
        "http://tauri.localhost/index.html"
    } else {
        "tauri://localhost/index.html"
    }
}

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
    pub custom_url: Option<String>,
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
            custom_url: None,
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

/// Maximum byte length allowed for a custom dashboard URL.
pub const MAX_DASHBOARD_URL_LEN: usize = 2048;

/// Validate a user-supplied custom web dashboard URL.
///
/// Only absolute `https://` URLs up to 2048 bytes with no ASCII control
/// characters, a non-empty remote host, and no embedded credentials are
/// accepted. `http://`, `javascript:`, `file:`, `data:`, `tauri.localhost`,
/// empty strings, and malformed URLs are rejected.
pub fn validate_dashboard_url(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL을 입력하세요.");
    }
    if trimmed.len() > MAX_DASHBOARD_URL_LEN {
        return Err("URL 길이가 너무 깁니다 (최대 2048바이트).");
    }
    if trimmed.chars().any(|ch| ch.is_ascii_control()) {
        return Err("URL에 제어 문자를 포함할 수 없습니다.");
    }
    let parsed = Url::parse(trimmed).map_err(|_| "올바른 URL 형식이 아닙니다.")?;
    if parsed.scheme() != "https" {
        return Err("https:// 주소만 연결할 수 있습니다.");
    }
    let host = parsed
        .host_str()
        .filter(|value| !value.is_empty())
        .ok_or("호스트 이름이 없습니다.")?;
    if host.eq_ignore_ascii_case("tauri.localhost") {
        return Err("로컬 내부 주소는 대시보드로 설정할 수 없습니다.");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL에 인증 정보를 포함할 수 없습니다.");
    }
    Ok(parsed.to_string())
}

/// Extract `(host, port)` for a TCP reachability probe of a validated HTTPS URL.
pub fn url_socket_target(raw: &str) -> Option<(String, u16)> {
    let normalized = validate_dashboard_url(raw).ok()?;
    let parsed = Url::parse(&normalized).ok()?;
    let host = parsed.host_str()?.to_string();
    let port = parsed.port_or_known_default().unwrap_or(443);
    Some((host, port))
}

/// Decide the startup target URL without touching the network when `custom_url` is unset.
pub fn startup_target_url(custom_url: Option<&str>, reachable: bool) -> String {
    match custom_url {
        Some(url) if reachable => url.to_string(),
        Some(_) => fallback_url().to_string(),
        None => local_index_url().to_string(),
    }
}

/// Return `true` only for the bundled local widget/fallback pages served by Tauri.
/// Used to gate privileged IPC commands so remote websites can never invoke them.
pub fn is_trusted_local_origin(raw: &str) -> bool {
    Url::parse(raw)
        .ok()
        .is_some_and(|url| is_local_app_url(&url))
}

/// What the WebView should do with a navigation target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationDecision {
    /// Keep inside the widget WebView (built-in local page, Lab, or configured custom URL origin).
    Allow,
    /// Hand off to the system default browser.
    OpenExternal,
    /// Refuse entirely.
    Deny,
}

/// Allowlist guard for WebView navigation without a custom dashboard URL.
pub fn navigation_decision(raw: &str) -> NavigationDecision {
    navigation_decision_with_custom_url(raw, None)
}

/// Allowlist guard for WebView navigation with an optional saved custom `https://` URL.
///
/// Built-in local pages (`index.html`, `fallback.html`), `https://lab.sonagi.space`,
/// and the saved custom URL's exact HTTPS origin may load inside the WebView.
/// Other HTTPS origins open in the system browser; HTTP, `javascript:`, `file:`,
/// and malformed URLs are always denied.
pub fn navigation_decision_with_custom_url(
    raw: &str,
    custom_url: Option<&str>,
) -> NavigationDecision {
    match Url::parse(raw) {
        Ok(url) => {
            if is_local_app_url(&url)
                || is_lab_url(&url)
                || custom_url
                    .and_then(|saved| Url::parse(saved).ok())
                    .is_some_and(|allowed| is_same_https_origin(&url, &allowed))
            {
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

fn is_same_https_origin(candidate: &Url, allowed: &Url) -> bool {
    candidate.scheme() == "https"
        && allowed.scheme() == "https"
        && candidate.host_str().is_some()
        && candidate.host_str() == allowed.host_str()
        && candidate.port_or_known_default() == allowed.port_or_known_default()
        && candidate.username().is_empty()
        && candidate.password().is_none()
}

fn is_local_app_url(url: &Url) -> bool {
    let path = url.path();
    let path_ok =
        path == "/" || path == "/index.html" || path == "/fallback.html" || path == "/fallback";
    let no_credentials = url.username().is_empty() && url.password().is_none();
    match url.scheme() {
        "tauri" => {
            url.host_str() == Some("localhost") && url.port().is_none() && no_credentials && path_ok
        }
        "http" | "https" => {
            url.host_str() == Some("tauri.localhost")
                && url.port().is_none()
                && no_credentials
                && path_ok
        }
        _ => false,
    }
}

/// Interpret the Win32 return code of `GetCurrentPackageFullName`.
///
/// Only `ERROR_SUCCESS` (0) and `ERROR_INSUFFICIENT_BUFFER` (122) indicate that
/// the current process has an MSIX/AppX package identity.
/// `APPMODEL_ERROR_NO_PACKAGE` (15700) and unexpected failures return `false`.
pub fn is_msix_package_query_result(status: u32) -> bool {
    matches!(status, WIN32_ERROR_SUCCESS | WIN32_ERROR_INSUFFICIENT_BUFFER)
}

/// Packaged MSIX apps must never write to `HKCU\...\Run`; they declare
/// `<desktop:StartupTask>` in `AppxManifest.xml` instead.
pub fn should_use_registry_autostart(is_packaged_msix: bool) -> bool {
    !is_packaged_msix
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
        assert_eq!(state.custom_url, None);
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
            custom_url: Some(LAB_WIDGET_URL.to_string()),
        };
        let json = serde_json::to_string(&state).expect("serialize state");
        assert!(json.contains("\"pinned_to_desktop\":true"));
        assert!(json.contains("\"always_on_top\":true"));
        assert!(json.contains("\"locked\":true"));
        assert!(json.contains("\"autostart\":true"));
        assert!(json.contains("\"custom_url\":\"https://lab.sonagi.space/?widget=1\""));
        let parsed: WidgetState = serde_json::from_str(&json).expect("deserialize state");
        assert_eq!(parsed, state);
    }

    #[test]
    fn v010_state_json_without_custom_url_deserializes_cleanly() {
        let legacy = r#"{
            "x": 1496,
            "y": 24,
            "width": 400,
            "height": 760,
            "pinned_to_desktop": true,
            "always_on_top": false,
            "locked": false,
            "autostart": true
        }"#;
        let parsed: WidgetState = serde_json::from_str(legacy).expect("deserialize legacy state");
        assert_eq!(parsed.x, Some(1496));
        assert_eq!(parsed.y, Some(24));
        assert_eq!(parsed.width, 400);
        assert_eq!(parsed.height, 760);
        assert!(parsed.pinned_to_desktop);
        assert!(!parsed.always_on_top);
        assert!(!parsed.locked);
        assert!(parsed.autostart);
        assert_eq!(parsed.custom_url, None);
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
        assert_eq!(partial.custom_url, None);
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
            custom_url: Some("https://dashboard.example.com/widget".to_string()),
        };
        state.save_to_path(&path).expect("save state");
        assert_eq!(WidgetState::load_from_path(&path), state);

        // Corrupt file -> defaults.
        fs::write(&path, "{not json").expect("write corrupt");
        assert_eq!(WidgetState::load_from_path(&path), WidgetState::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_dashboard_url_accepts_https_and_rejects_unsafe() {
        assert_eq!(
            validate_dashboard_url("  https://lab.sonagi.space/?widget=1  "),
            Ok(LAB_WIDGET_URL.to_string())
        );
        assert_eq!(
            validate_dashboard_url("https://dashboard.example.com"),
            Ok("https://dashboard.example.com/".to_string())
        );
        assert_eq!(
            validate_dashboard_url("https://dash.example.com:8443/app?tab=1"),
            Ok("https://dash.example.com:8443/app?tab=1".to_string())
        );

        for invalid in [
            "",
            "   ",
            "not a url",
            "http://lab.sonagi.space/?widget=1",
            "http://example.com/",
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "file:///C:/Windows/System32/cmd.exe",
            "data:text/html,<h1>x</h1>",
            "ftp://example.com/file",
            "https://user:pass@example.com/",
            "https://tauri.localhost/index.html",
            "https://",
        ] {
            assert!(
                validate_dashboard_url(invalid).is_err(),
                "{invalid} must be rejected"
            );
        }
    }

    #[test]
    fn validate_dashboard_url_rejects_oversized_and_control_characters() {
        let prefix = "https://example.com/";
        let exact = format!("{prefix}{}", "a".repeat(MAX_DASHBOARD_URL_LEN - prefix.len()));
        assert_eq!(exact.len(), MAX_DASHBOARD_URL_LEN);
        assert!(validate_dashboard_url(&exact).is_ok());

        let too_long = format!("{exact}a");
        assert_eq!(too_long.len(), MAX_DASHBOARD_URL_LEN + 1);
        assert!(validate_dashboard_url(&too_long).is_err());

        for with_ctrl in [
            "https://example.com/\tpath",
            "https://example.com/\npath",
            "https://example.com/\rpath",
            "https://example.com/\0path",
            "https://ex\tample.com/",
            "https://example.com/\x1f",
            "https://example.com/\x7f",
        ] {
            assert!(
                validate_dashboard_url(with_ctrl).is_err(),
                "{with_ctrl:?} must be rejected"
            );
        }
    }

    #[test]
    fn url_socket_target_parses_default_and_custom_ports() {
        assert_eq!(
            url_socket_target(LAB_WIDGET_URL),
            Some(("lab.sonagi.space".to_string(), 443))
        );
        assert_eq!(
            url_socket_target("https://dash.example.com:8443/view"),
            Some(("dash.example.com".to_string(), 8443))
        );
        assert_eq!(url_socket_target("http://example.com/"), None);
        assert_eq!(url_socket_target("javascript:alert(1)"), None);
    }

    #[test]
    fn startup_target_defaults_to_local_index_without_network() {
        assert_eq!(startup_target_url(None, false), local_index_url());
        assert_eq!(startup_target_url(None, true), local_index_url());
        assert_eq!(
            startup_target_url(Some(LAB_WIDGET_URL), true),
            LAB_WIDGET_URL
        );
        assert_eq!(
            startup_target_url(Some(LAB_WIDGET_URL), false),
            fallback_url()
        );
    }

    #[test]
    fn trusted_local_origin_guard_allows_only_bundled_pages() {
        for trusted in [
            local_index_url(),
            fallback_url(),
            "http://tauri.localhost/",
            "http://tauri.localhost/index.html",
            "http://tauri.localhost/fallback.html",
            "https://tauri.localhost/index.html",
            "tauri://localhost/",
            "tauri://localhost/index.html",
            "tauri://localhost/fallback.html",
        ] {
            assert!(
                is_trusted_local_origin(trusted),
                "{trusted} must be trusted local origin"
            );
        }

        for untrusted in [
            "",
            "not a url",
            LAB_WIDGET_URL,
            "https://dashboard.example.com/",
            "http://tauri.localhost:8080/index.html",
            "https://tauri.localhost.evil.example/index.html",
            "https://tauri.localhost@evil.example/index.html",
            "tauri://localhost.evil.example/index.html",
            "http://tauri.localhost/evil/path.html",
            "javascript:alert(1)",
            "file:///C:/index.html",
        ] {
            assert!(
                !is_trusted_local_origin(untrusted),
                "{untrusted} must NOT be trusted local origin"
            );
        }
    }

    #[test]
    fn msix_package_query_and_autostart_policy() {
        assert!(!is_msix_package_query_result(
            WIN32_APPMODEL_ERROR_NO_PACKAGE
        ));
        assert!(is_msix_package_query_result(WIN32_ERROR_INSUFFICIENT_BUFFER));
        assert!(is_msix_package_query_result(WIN32_ERROR_SUCCESS));
        assert!(!is_msix_package_query_result(5));

        assert!(!should_use_registry_autostart(true));
        assert!(should_use_registry_autostart(false));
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
    fn url_allowlist_accepts_local_pages() {
        assert!(is_allowed_in_app("http://tauri.localhost/index.html"));
        assert!(is_allowed_in_app("http://tauri.localhost/fallback.html"));
        assert!(is_allowed_in_app("https://tauri.localhost/fallback.html"));
        assert!(is_allowed_in_app("tauri://localhost/index.html"));
        assert!(is_allowed_in_app("tauri://localhost/fallback.html"));
        assert!(is_allowed_in_app("http://tauri.localhost/"));
        assert!(is_allowed_in_app(local_index_url()));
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
    fn navigation_decision_supports_custom_https_origin() {
        let custom = Some("https://dash.example.com:8443/home");
        assert_eq!(
            navigation_decision_with_custom_url("https://dash.example.com:8443/settings", custom),
            NavigationDecision::Allow
        );
        assert_eq!(
            navigation_decision_with_custom_url("https://dash.example.com/settings", custom),
            NavigationDecision::OpenExternal
        );
        assert_eq!(
            navigation_decision_with_custom_url("https://other.example.com/", custom),
            NavigationDecision::OpenExternal
        );
        assert_eq!(
            navigation_decision_with_custom_url("http://dash.example.com:8443/home", custom),
            NavigationDecision::Deny
        );
        assert_eq!(
            navigation_decision_with_custom_url("javascript:alert(1)", custom),
            NavigationDecision::Deny
        );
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
