//! Pure, platform-independent logic for the SONAGI desktop widget.
//!
//! Kept free of Tauri and Win32 dependencies so `cargo test --lib` can run
//! quickly on any host.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use url::Url;

pub const LAB_HOST: &str = "lab.sonagi.space";
pub const LAB_HOME_URL: &str = "https://lab.sonagi.space/";
pub const LAB_WIDGET_URL: &str = "https://lab.sonagi.space/?widget=1";
pub const INDEX_FILE: &str = "index.html";
pub const FALLBACK_FILE: &str = "fallback.html";

/// Tauri event name pushed to `fallback.html` whenever recovery status updates.
pub const RECOVERY_STATUS_EVENT: &str = "sonagi://recovery-status";
/// Title sentinel set by the read-only DOM error detector when WebView2 itself
/// renders a Cloudflare 1033 / Tunnel error page (without exposing any remote IPC).
pub const DOM_CLOUDFLARE_ERROR_SENTINEL: &str = "__SONAGI_CLOUDFLARE_ERROR__";
/// Title sentinel set by the read-only DOM error detector when WebView2 renders
/// its built-in Chromium/Edge network error DOM (`#main-frame-error` / `body.neterror`).
pub const DOM_NETERROR_SENTINEL: &str = "__SONAGI_NETERROR__";

/// Gentle auto-retry backoff schedule (never stops permanently).
pub const INITIAL_RETRY_DELAY_MS: u64 = 2_000;
pub const MEDIUM_RETRY_DELAY_MS: u64 = 3_000;
pub const MAX_RETRY_DELAY_MS: u64 = 5_000;
/// Maximum response body bytes inspected during an HTTP health probe.
pub const PROBE_BODY_SNIPPET_LIMIT: usize = 16 * 1024;

/// Maximum character count (Unicode scalar values) for a reminder toast title.
pub const REMINDER_TITLE_MAX_CHARS: usize = 120;
/// Maximum character count (Unicode scalar values) for a reminder toast body.
pub const REMINDER_BODY_MAX_CHARS: usize = 300;
/// Maximum number of reminder notifications allowed per sliding rate-limit window.
pub const REMINDER_RATE_LIMIT_MAX: usize = 12;
/// Duration of the sliding rate-limit window for reminder notifications.
pub const REMINDER_RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);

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

/// Return `true` only for the strict `https://lab.sonagi.space` origin
/// (scheme `https`, host `lab.sonagi.space`, default port 443, no credentials).
/// Used as defense-in-depth to gate the native reminder toast bridge.
pub fn is_trusted_lab_origin(raw: &str) -> bool {
    if raw.chars().any(|ch| ch.is_ascii_control()) {
        return false;
    }
    Url::parse(raw).ok().is_some_and(|url| is_lab_url(&url))
}

/// Sanitized and validated payload for a native reminder toast notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderNotification {
    pub title: String,
    pub body: String,
}

fn truncate_chars(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => &text[..byte_idx],
        None => text,
    }
}

/// Sanitize a reminder notification title into a single trimmed line capped at
/// [`REMINDER_TITLE_MAX_CHARS`] characters.
pub fn sanitize_reminder_title(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter_map(|ch| match ch {
            '\r' | '\n' | '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect();

    let mut normalized = String::new();
    for word in cleaned.split_whitespace() {
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        normalized.push_str(word);
    }

    truncate_chars(&normalized, REMINDER_TITLE_MAX_CHARS)
        .trim_end()
        .to_string()
}

/// Sanitize a reminder notification body, normalizing line endings and
/// whitespace, stripping control characters, and capping at
/// [`REMINDER_BODY_MAX_CHARS`] characters.
pub fn sanitize_reminder_body(raw: &str) -> String {
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    for raw_line in unified.split('\n') {
        let cleaned_line: String = raw_line
            .chars()
            .filter_map(|ch| match ch {
                '\t' => Some(' '),
                c if c.is_control() => None,
                c => Some(c),
            })
            .collect();
        let mut normalized_line = String::new();
        for word in cleaned_line.split_whitespace() {
            if !normalized_line.is_empty() {
                normalized_line.push(' ');
            }
            normalized_line.push_str(word);
        }
        if !normalized_line.is_empty() {
            lines.push(normalized_line);
        }
    }

    let joined = lines.join("\n");
    truncate_chars(&joined, REMINDER_BODY_MAX_CHARS)
        .trim_end()
        .to_string()
}

/// Sanitize and validate reminder toast title/body inputs.
///
/// - Strips control characters (`char::is_control`), converting `\r`/`\n`/`\t`
///   to single spaces in the title and normalizing line endings/whitespace in
///   the body.
/// - Trims surrounding whitespace and rejects blank titles.
/// - Caps `title` to [`REMINDER_TITLE_MAX_CHARS`] (120) chars and `body` to
///   [`REMINDER_BODY_MAX_CHARS`] (300) chars.
pub fn sanitize_reminder_notification(
    title: &str,
    body: &str,
) -> Result<ReminderNotification, &'static str> {
    let clean_title = sanitize_reminder_title(title);
    if clean_title.is_empty() {
        return Err("reminder title must not be blank");
    }
    let clean_body = sanitize_reminder_body(body);
    Ok(ReminderNotification {
        title: clean_title,
        body: clean_body,
    })
}

/// Sliding-window rate limiter preventing toast floods from a misbehaving page.
#[derive(Debug, Clone)]
pub struct NotificationRateLimiter {
    max_events: usize,
    window: Duration,
    timestamps: VecDeque<Instant>,
}

impl NotificationRateLimiter {
    pub fn new(max_events: usize, window: Duration) -> Self {
        Self {
            max_events,
            window,
            timestamps: VecDeque::with_capacity(max_events),
        }
    }

    /// Record a notification attempt at `now`.
    /// Returns `true` if allowed, or `false` if the sliding window is full.
    pub fn check_and_record(&mut self, now: Instant) -> bool {
        self.prune_expired(now);
        if self.max_events == 0 || self.timestamps.len() >= self.max_events {
            return false;
        }
        self.timestamps.push_back(now);
        true
    }

    /// Remaining capacity within the current sliding window at `now`.
    pub fn remaining(&mut self, now: Instant) -> usize {
        self.prune_expired(now);
        self.max_events.saturating_sub(self.timestamps.len())
    }

    fn prune_expired(&mut self, now: Instant) {
        while let Some(&oldest) = self.timestamps.front() {
            if now.saturating_duration_since(oldest) >= self.window {
                self.timestamps.pop_front();
            } else {
                break;
            }
        }
    }
}

impl Default for NotificationRateLimiter {
    fn default() -> Self {
        Self::new(REMINDER_RATE_LIMIT_MAX, REMINDER_RATE_LIMIT_WINDOW)
    }
}

/// Return `true` if `raw` points to the built-in local widget mode (`index.html` or `/`).
pub fn is_local_index_page(raw: &str) -> bool {
    Url::parse(raw)
        .ok()
        .is_some_and(|url| is_local_app_url(&url) && matches!(url.path(), "/" | "/index.html"))
}

/// Return `true` if `raw` points to the built-in waiting/fallback page (`fallback.html`).
pub fn is_local_fallback_page(raw: &str) -> bool {
    Url::parse(raw).ok().is_some_and(|url| {
        is_local_app_url(&url) && matches!(url.path(), "/fallback.html" | "/fallback")
    })
}

/// Return `true` for WebView2/Chromium/Firefox internal network error URLs.
pub fn is_webview_error_url(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.starts_with("chrome-error://")
        || lower.starts_with("edge-error://")
        || lower.starts_with("about:neterror")
        || lower.starts_with("res://ieframe.dll/")
}

/// Classification of an unsuccessful dashboard health probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeFailureKind {
    ConnectionFailed,
    CloudflareTunnelError,
    ServerError,
    HttpStatusError,
    UnexpectedBody,
}

/// Deterministic outcome of probing a dashboard URL for readiness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProbeAssessment {
    pub healthy: bool,
    pub status_code: Option<u16>,
    pub failure_kind: Option<ProbeFailureKind>,
    pub headline: String,
    pub detail: String,
}

impl ProbeAssessment {
    pub fn healthy(status_code: u16) -> Self {
        Self {
            healthy: true,
            status_code: Some(status_code),
            failure_kind: None,
            headline: "연결 완료".to_string(),
            detail: "대시보드를 여는 중...".to_string(),
        }
    }

    pub fn connection_failed(target_url: &str, reason: impl Into<String>) -> Self {
        let detail = reason.into();
        let detail = if detail.trim().is_empty() {
            "서버에 연결할 수 없습니다 — 네트워크 연결 대기 중".to_string()
        } else {
            detail
        };
        Self {
            healthy: false,
            status_code: None,
            failure_kind: Some(ProbeFailureKind::ConnectionFailed),
            headline: waiting_headline(target_url, Some(ProbeFailureKind::ConnectionFailed))
                .to_string(),
            detail,
        }
    }

    pub fn cloudflare_tunnel_error(status_code: Option<u16>, detail: impl Into<String>) -> Self {
        Self {
            healthy: false,
            status_code,
            failure_kind: Some(ProbeFailureKind::CloudflareTunnelError),
            headline: "Tailscale 연결 대기 중...".to_string(),
            detail: detail.into(),
        }
    }
}

/// Choose a calm Korean waiting headline for the target URL and failure kind.
pub fn waiting_headline(target_url: &str, failure_kind: Option<ProbeFailureKind>) -> &'static str {
    if failure_kind == Some(ProbeFailureKind::CloudflareTunnelError) || is_sonagi_host(target_url) {
        "Tailscale 연결 대기 중..."
    } else {
        "대시보드 연결 대기 중..."
    }
}

fn is_sonagi_host(raw: &str) -> bool {
    Url::parse(raw)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|host| host == LAB_HOST || host.ends_with(".sonagi.space"))
}

/// Gentle retry backoff in milliseconds:
/// - attempts 1..=10: 2s (fast recovery right after boot / wake)
/// - attempts 11..=20: 3s
/// - attempts 21+: 5s (capped permanently, never gives up)
pub fn next_retry_delay_ms(attempt: u32) -> u64 {
    match attempt {
        0..=10 => INITIAL_RETRY_DELAY_MS,
        11..=20 => MEDIUM_RETRY_DELAY_MS,
        _ => MAX_RETRY_DELAY_MS,
    }
}

/// Gentle retry backoff as a [`Duration`].
pub fn next_retry_delay(attempt: u32) -> Duration {
    Duration::from_millis(next_retry_delay_ms(attempt))
}

/// Extract the text inside `<title>...</title>` from an HTML snippet (ASCII case-insensitive).
pub fn extract_html_title(body_snippet: &str) -> Option<String> {
    let lower = body_snippet.to_ascii_lowercase();
    let open_start = lower.find("<title")?;
    let after_open = &body_snippet[open_start..];
    let gt_offset = after_open.find('>')?;
    let content_start = open_start + gt_offset + 1;
    let close_offset = lower[content_start..].find("</title>")?;
    let title = body_snippet[content_start..content_start + close_offset].trim();
    if title.is_empty() {
        None
    } else {
        Some(title.to_string())
    }
}

/// Classify an unambiguous error page title (or DOM detector sentinel) into a
/// tailored [`ProbeAssessment`] without mislabeling non-Cloudflare 502/503/504
/// or built-in WebView2 neterror pages as Cloudflare Error 1033.
pub fn assess_error_page_title(target_url: &str, title: &str) -> Option<ProbeAssessment> {
    let lower = title.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }

    if lower == DOM_NETERROR_SENTINEL.to_ascii_lowercase() {
        return Some(ProbeAssessment::connection_failed(
            target_url,
            "페이지를 불러오지 못했습니다 — 네트워크 또는 Tailscale 연결 대기 중",
        ));
    }

    if lower == DOM_CLOUDFLARE_ERROR_SENTINEL.to_ascii_lowercase()
        || lower.contains("cloudflare tunnel error")
        || lower.contains("argo tunnel error")
        || lower.contains("error code: 1033")
        || lower.contains("error 1033")
        || (lower.contains("1033") && lower.contains("cloudflare"))
        || lower.contains("| 530:")
        || lower.contains("530 origin dns error")
        || lower.contains("530: origin dns error")
    {
        return Some(ProbeAssessment::cloudflare_tunnel_error(
            Some(530),
            "Cloudflare Tunnel 오류 (HTTP 530 / Error 1033) 감지 — Tailscale DNS 연결 대기 중",
        ));
    }

    for (code, markers) in [
        (520_u16, &["520 web server", "| 520:"][..]),
        (521_u16, &["521 web server", "| 521:"][..]),
        (522_u16, &["522 connection timed out", "| 522:"][..]),
        (523_u16, &["523 origin is unreachable", "| 523:"][..]),
        (524_u16, &["524 a timeout occurred", "| 524:"][..]),
        (525_u16, &["525 ssl handshake failed", "| 525:"][..]),
        (526_u16, &["526 invalid ssl certificate", "| 526:"][..]),
    ] {
        if markers.iter().any(|marker| lower.contains(marker)) {
            return Some(ProbeAssessment::cloudflare_tunnel_error(
                Some(code),
                format!("Cloudflare 원본 연결 오류 (HTTP {code}) 감지 — Tailscale 연결 대기 중"),
            ));
        }
    }

    for (code, markers) in [
        (502_u16, &["502 bad gateway"][..]),
        (
            503_u16,
            &[
                "503 service unavailable",
                "503 service temporarily unavailable",
            ][..],
        ),
        (
            504_u16,
            &["504 gateway time-out", "504 gateway timeout"][..],
        ),
    ] {
        if markers.iter().any(|marker| lower.contains(marker)) {
            return Some(ProbeAssessment {
                healthy: false,
                status_code: Some(code),
                failure_kind: Some(ProbeFailureKind::ServerError),
                headline: waiting_headline(target_url, Some(ProbeFailureKind::ServerError))
                    .to_string(),
                detail: format!("서버 응답 오류 (HTTP {code}) 감지 — 정상 응답 대기 중"),
            });
        }
    }

    None
}

/// Detect unambiguous Cloudflare Tunnel / 5xx error page titles (or our DOM sentinels).
pub fn is_error_page_title(title: &str) -> bool {
    assess_error_page_title(LAB_WIDGET_URL, title).is_some()
}

/// Detect strict Cloudflare error DOM/title/plain-text markers safe to apply even
/// to HTTP 200 responses from non-Cloudflare origins without false-positiving on
/// dashboard content (e.g. a task titled "Fix Cloudflare Error 1033").
pub fn is_strict_cloudflare_error_body(body_snippet: &str) -> bool {
    let trimmed = body_snippet.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();

    // Strong Cloudflare error DOM signatures.
    if lower.contains("cf-error-details")
        || lower.contains("cf-error-code")
        || lower.contains("cf-error-overview")
    {
        return true;
    }

    // Cloudflare's minimal plain-text 530 body is literally `error code: 1033`
    // (or a short plain-text tunnel error snippet).
    if lower == "error code: 1033"
        || (lower.len() <= 256
            && (lower.contains("error code: 1033")
                || lower.contains("error 1033")
                || lower.contains("cloudflare tunnel error")
                || lower.contains("argo tunnel error")))
    {
        return true;
    }

    // Cloudflare bot/interstitial challenge page.
    if lower.contains("cf-challenge")
        || (lower.contains("challenge-platform") && lower.contains("cloudflare"))
    {
        return true;
    }

    if let Some(title) = extract_html_title(trimmed) {
        let title_lower = title.to_ascii_lowercase();
        if title_lower.contains("cloudflare tunnel")
            || title_lower.contains("argo tunnel")
            || title_lower.contains("error 1033")
            || title_lower.contains("error code: 1033")
            || (title_lower.contains("1033") && title_lower.contains("cloudflare"))
            || title_lower.contains("| 530:")
            || title_lower.contains("530 origin dns error")
            || (title_lower.contains("just a moment") && lower.contains("cloudflare"))
        {
            return true;
        }
    }

    false
}

/// Detect Cloudflare Tunnel / Error 1033 / interstitial challenge markers in a response body,
/// including looser body-text heuristics intended for non-200 or Cloudflare-served responses.
pub fn is_cloudflare_error_body(body_snippet: &str) -> bool {
    if is_strict_cloudflare_error_body(body_snippet) {
        return true;
    }
    let lower = body_snippet.trim().to_ascii_lowercase();
    if lower.contains("cloudflare tunnel error") || lower.contains("argo tunnel error") {
        return true;
    }
    (lower.contains("error code: 1033") || lower.contains("error 1033"))
        && (lower.contains("cloudflare") || lower.contains("ray id"))
}

/// Return `true` when `content_type` is absent or specifies HTML/XHTML.
pub fn is_html_content_type(content_type: Option<&str>) -> bool {
    let Some(raw) = content_type else {
        return true;
    };
    let media_type = raw
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    media_type.is_empty() || media_type == "text/html" || media_type == "application/xhtml+xml"
}

/// Basic check that a response body snippet contains HTML markup rather than plain-text errors.
pub fn looks_like_html_document(body_snippet: &str) -> bool {
    let lower = body_snippet.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    lower.contains("<!doctype html")
        || lower.contains("<html")
        || lower.contains("<head")
        || lower.contains("<body")
        || lower.contains("<main")
        || lower.contains("<div")
        || lower.contains("<section")
        || lower.contains("<script")
        || lower.contains("<title")
}

/// Evaluate an HTTP health probe response for the configured dashboard URL.
///
/// A response is considered healthy ONLY when:
/// 1. HTTP status is `200 OK` (not 530, not 5xx, not 4xx).
/// 2. The response is NOT a Cloudflare Tunnel / Error 1033 / challenge / gateway error page.
/// 3. Content-Type (when present) is HTML/XHTML and the body looks like a real HTML document.
pub fn evaluate_http_probe(
    target_url: &str,
    status_code: u16,
    content_type: Option<&str>,
    server_header: Option<&str>,
    body_snippet: &str,
) -> ProbeAssessment {
    let is_cloudflare_server = server_header
        .map(|value| value.to_ascii_lowercase().contains("cloudflare"))
        .unwrap_or(false);

    // 1. Explicit HTTP 530 (Cloudflare Origin DNS / Tunnel Error 1033).
    if status_code == 530 {
        return ProbeAssessment::cloudflare_tunnel_error(
            Some(530),
            "Cloudflare Tunnel 오류 (HTTP 530 / Error 1033) — Tailscale DNS 활성화 대기 중",
        );
    }

    // 2. Response body matching Cloudflare Error 1033 / Tunnel error / challenge.
    // Gate loose body-text heuristics ("error 1033" + "cloudflare") on non-200
    // or Cloudflare-served responses so a healthy HTTP 200 dashboard displaying
    // user tasks like "Fix Cloudflare Error 1033" never false-positives.
    let cloudflare_body_matched = if status_code != 200 || is_cloudflare_server {
        is_cloudflare_error_body(body_snippet)
    } else {
        is_strict_cloudflare_error_body(body_snippet)
    };
    if cloudflare_body_matched {
        let detail = if status_code == 200 {
            "Cloudflare 오류 페이지(Error 1033)가 감지됨 — Tailscale DNS 활성화 대기 중".to_string()
        } else {
            format!(
                "Cloudflare Tunnel 오류 (HTTP {status_code} / Error 1033) — Tailscale DNS 활성화 대기 중"
            )
        };
        return ProbeAssessment::cloudflare_tunnel_error(Some(status_code), detail);
    }

    // 3. Other 5xx server / gateway errors.
    if (500..=599).contains(&status_code) {
        if is_cloudflare_server && (520..=530).contains(&status_code) {
            return ProbeAssessment::cloudflare_tunnel_error(
                Some(status_code),
                format!("Cloudflare 원본 연결 오류 (HTTP {status_code}) — Tailscale 연결 대기 중"),
            );
        }
        return ProbeAssessment {
            healthy: false,
            status_code: Some(status_code),
            failure_kind: Some(ProbeFailureKind::ServerError),
            headline: waiting_headline(target_url, Some(ProbeFailureKind::ServerError)).to_string(),
            detail: format!("서버 응답 오류 (HTTP {status_code}) — 정상 응답 대기 중"),
        };
    }

    // 4. Require HTTP 200 OK.
    if status_code != 200 {
        return ProbeAssessment {
            healthy: false,
            status_code: Some(status_code),
            failure_kind: Some(ProbeFailureKind::HttpStatusError),
            headline: waiting_headline(target_url, Some(ProbeFailureKind::HttpStatusError))
                .to_string(),
            detail: format!("대시보드 응답 오류 (HTTP {status_code}) — 정상 응답 대기 중"),
        };
    }

    // 5. Reject non-HTML content types (e.g. text/plain error snippets) and non-HTML bodies.
    if !is_html_content_type(content_type) {
        return ProbeAssessment {
            healthy: false,
            status_code: Some(status_code),
            failure_kind: Some(ProbeFailureKind::UnexpectedBody),
            headline: waiting_headline(target_url, Some(ProbeFailureKind::UnexpectedBody))
                .to_string(),
            detail: "웹 대시보드 HTML이 아닌 응답을 받았습니다 — 정상 연결 대기 중".to_string(),
        };
    }

    if !looks_like_html_document(body_snippet) {
        return ProbeAssessment {
            healthy: false,
            status_code: Some(status_code),
            failure_kind: Some(ProbeFailureKind::UnexpectedBody),
            headline: waiting_headline(target_url, Some(ProbeFailureKind::UnexpectedBody))
                .to_string(),
            detail: "대시보드 HTML 응답을 아직 확인하지 못했습니다 — 정상 연결 대기 중".to_string(),
        };
    }

    // 6. Catch gateway error pages even if a proxy misreports HTTP 200.
    if let Some(title) = extract_html_title(body_snippet) {
        if is_error_page_title(&title) {
            return ProbeAssessment {
                healthy: false,
                status_code: Some(status_code),
                failure_kind: Some(ProbeFailureKind::ServerError),
                headline: waiting_headline(target_url, Some(ProbeFailureKind::ServerError))
                    .to_string(),
                detail: format!("오류 페이지가 감지되었습니다 ({title}) — 정상 응답 대기 중"),
            };
        }
    }

    ProbeAssessment::healthy(status_code)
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
    matches!(
        status,
        WIN32_ERROR_SUCCESS | WIN32_ERROR_INSUFFICIENT_BUFFER
    )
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
        let exact = format!(
            "{prefix}{}",
            "a".repeat(MAX_DASHBOARD_URL_LEN - prefix.len())
        );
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
        assert!(is_msix_package_query_result(
            WIN32_ERROR_INSUFFICIENT_BUFFER
        ));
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

    #[test]
    fn probe_rejects_cloudflare_530_text_plain_1033() {
        let result = evaluate_http_probe(
            LAB_WIDGET_URL,
            530,
            Some("text/plain; charset=UTF-8"),
            Some("cloudflare"),
            "error code: 1033",
        );
        assert!(!result.healthy);
        assert_eq!(result.status_code, Some(530));
        assert_eq!(
            result.failure_kind,
            Some(ProbeFailureKind::CloudflareTunnelError)
        );
        assert_eq!(result.headline, "Tailscale 연결 대기 중...");
    }

    #[test]
    fn probe_rejects_cloudflare_530_html_error_page() {
        let html = r#"<!DOCTYPE html>
<html>
<head><title>Cloudflare Tunnel error | lab.sonagi.space | 1033</title></head>
<body>
  <div id="cf-error-details">
    <span class="cf-error-code">1033</span>
    <h1>Argo Tunnel error</h1>
    <p>You've requested a page on a website (lab.sonagi.space) that is on the Cloudflare network.</p>
  </div>
</body>
</html>"#;
        let result = evaluate_http_probe(
            LAB_WIDGET_URL,
            530,
            Some("text/html; charset=utf-8"),
            Some("cloudflare"),
            html,
        );
        assert!(!result.healthy);
        assert_eq!(result.status_code, Some(530));
        assert_eq!(
            result.failure_kind,
            Some(ProbeFailureKind::CloudflareTunnelError)
        );
    }

    #[test]
    fn probe_rejects_error_1033_even_if_http_200_is_returned() {
        let plain = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/html; charset=utf-8"),
            Some("cloudflare"),
            "error code: 1033",
        );
        assert!(!plain.healthy);
        assert_eq!(
            plain.failure_kind,
            Some(ProbeFailureKind::CloudflareTunnelError)
        );

        let html = r#"<!DOCTYPE html><html><head><title>Error 1033 | Cloudflare</title></head><body><div id="cf-error-details">Cloudflare Tunnel error</div></body></html>"#;
        let result = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/html"),
            Some("cloudflare"),
            html,
        );
        assert!(!result.healthy);
        assert_eq!(
            result.failure_kind,
            Some(ProbeFailureKind::CloudflareTunnelError)
        );
    }

    #[test]
    fn probe_rejects_5xx_4xx_and_non_html_responses() {
        let err_502 = evaluate_http_probe(
            LAB_WIDGET_URL,
            502,
            Some("text/html"),
            Some("openresty"),
            "<html><head><title>502 Bad Gateway</title></head><body>502 Bad Gateway</body></html>",
        );
        assert!(!err_502.healthy);
        assert_eq!(err_502.status_code, Some(502));
        assert_eq!(err_502.failure_kind, Some(ProbeFailureKind::ServerError));

        let err_522 = evaluate_http_probe(
            LAB_WIDGET_URL,
            522,
            Some("text/html"),
            Some("cloudflare"),
            "<html><head><title>lab.sonagi.space | 522: Connection timed out</title></head><body>Timed out</body></html>",
        );
        assert!(!err_522.healthy);
        assert_eq!(
            err_522.failure_kind,
            Some(ProbeFailureKind::CloudflareTunnelError)
        );

        let err_404 = evaluate_http_probe(
            "https://dashboard.example.com/",
            404,
            Some("text/html"),
            None,
            "<html><body>Not Found</body></html>",
        );
        assert!(!err_404.healthy);
        assert_eq!(err_404.status_code, Some(404));
        assert_eq!(
            err_404.failure_kind,
            Some(ProbeFailureKind::HttpStatusError)
        );
        assert_eq!(err_404.headline, "대시보드 연결 대기 중...");

        let non_html_ct = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/plain; charset=utf-8"),
            Some("openresty"),
            "ok",
        );
        assert!(!non_html_ct.healthy);
        assert_eq!(
            non_html_ct.failure_kind,
            Some(ProbeFailureKind::UnexpectedBody)
        );

        let empty_body = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/html; charset=utf-8"),
            Some("openresty"),
            "   \n\t ",
        );
        assert!(!empty_body.healthy);
        assert_eq!(
            empty_body.failure_kind,
            Some(ProbeFailureKind::UnexpectedBody)
        );

        let plain_body = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/html"),
            Some("openresty"),
            "not html content at all",
        );
        assert!(!plain_body.healthy);
        assert_eq!(
            plain_body.failure_kind,
            Some(ProbeFailureKind::UnexpectedBody)
        );
    }

    #[test]
    fn probe_accepts_healthy_200_widget_html() {
        let lab_html = r#"<!DOCTYPE html>
<html lang="ko">
<head>
<meta charset="utf-8">
<title>SONAGI LAB — 내부 전용 관문 · 도메인 디렉터리</title>
</head>
<body><main><h1>SONAGI LAB</h1></main></body>
</html>"#;
        let result = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/html; charset=utf-8"),
            Some("openresty"),
            lab_html,
        );
        assert!(result.healthy);
        assert_eq!(result.status_code, Some(200));
        assert_eq!(result.failure_kind, None);

        // A legitimate dashboard page mentioning "Fix Cloudflare Error 1033"
        // (and even "Cloudflare Tunnel error") inside user tasks must still pass
        // when served as HTTP 200 from a non-Cloudflare origin.
        let dashboard_with_task = format!(
            "<!DOCTYPE html><html><head><title>SONAGI LAB</title></head><body><main><ul><li>Fix Cloudflare Error 1033 startup issue</li><li>Document Cloudflare Tunnel error handling</li>{}</ul></main></body></html>",
            "<li>Regular task</li>".repeat(20)
        );
        let ok = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/html; charset=utf-8"),
            Some("openresty"),
            &dashboard_with_task,
        );
        assert!(ok.healthy);

        // The same loose body text served by Cloudflare itself is still rejected.
        let cf_served = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/html; charset=utf-8"),
            Some("cloudflare"),
            &dashboard_with_task,
        );
        assert!(!cf_served.healthy);
        assert_eq!(
            cf_served.failure_kind,
            Some(ProbeFailureKind::CloudflareTunnelError)
        );

        // Generic third-party custom HTTPS dashboard without server header also passes.
        let custom = evaluate_http_probe(
            "https://dashboard.example.com/home",
            200,
            Some("text/html"),
            None,
            "<!doctype html><html><body><div>Dashboard</div></body></html>",
        );
        assert!(custom.healthy);
    }

    #[test]
    fn probe_connection_failed_classifies_cleanly() {
        let lab_err = ProbeAssessment::connection_failed(LAB_WIDGET_URL, "DNS lookup failed");
        assert!(!lab_err.healthy);
        assert_eq!(lab_err.status_code, None);
        assert_eq!(
            lab_err.failure_kind,
            Some(ProbeFailureKind::ConnectionFailed)
        );
        assert_eq!(lab_err.headline, "Tailscale 연결 대기 중...");

        let custom_err =
            ProbeAssessment::connection_failed("https://dashboard.example.com/", "timed out");
        assert!(!custom_err.healthy);
        assert_eq!(custom_err.headline, "대시보드 연결 대기 중...");
    }

    #[test]
    fn retry_backoff_starts_fast_and_caps_permanently_at_5s() {
        assert_eq!(next_retry_delay_ms(0), 2_000);
        for attempt in 1..=10 {
            assert_eq!(next_retry_delay_ms(attempt), 2_000);
        }
        for attempt in 11..=20 {
            assert_eq!(next_retry_delay_ms(attempt), 3_000);
        }
        for attempt in [21, 50, 500, 10_000, u32::MAX] {
            assert_eq!(next_retry_delay_ms(attempt), 5_000);
            assert_eq!(next_retry_delay(attempt), Duration::from_secs(5));
        }

        // Monotonic non-decreasing across all steps.
        let mut prev = next_retry_delay_ms(1);
        for attempt in 2..=30 {
            let next = next_retry_delay_ms(attempt);
            assert!(next >= prev);
            prev = next;
        }
    }

    #[test]
    fn error_page_title_and_webview_error_url_detection() {
        for err_title in [
            DOM_CLOUDFLARE_ERROR_SENTINEL,
            DOM_NETERROR_SENTINEL,
            "Cloudflare Tunnel error | lab.sonagi.space | 1033",
            "Argo Tunnel error",
            "Error 1033",
            "error code: 1033",
            "lab.sonagi.space | 530: Origin DNS error",
            "502 Bad Gateway",
            "503 Service Temporarily Unavailable",
            "504 Gateway Time-out",
            "lab.sonagi.space | 522: Connection timed out",
        ] {
            assert!(
                is_error_page_title(err_title),
                "{err_title} should be detected as error page title"
            );
        }

        // Verify assess_error_page_title preserves distinct failure kinds/messages
        // instead of mislabeling 502/503/504 or built-in neterror as Cloudflare 1033.
        let neterr = assess_error_page_title(LAB_WIDGET_URL, DOM_NETERROR_SENTINEL)
            .expect("neterror sentinel assessed");
        assert_eq!(
            neterr.failure_kind,
            Some(ProbeFailureKind::ConnectionFailed)
        );
        assert_eq!(neterr.status_code, None);
        assert!(!neterr.detail.contains("1033"));

        let err_502 = assess_error_page_title("https://dashboard.example.com/", "502 Bad Gateway")
            .expect("502 title assessed");
        assert_eq!(err_502.failure_kind, Some(ProbeFailureKind::ServerError));
        assert_eq!(err_502.status_code, Some(502));
        assert_eq!(err_502.headline, "대시보드 연결 대기 중...");
        assert!(err_502.detail.contains("502"));
        assert!(!err_502.detail.contains("1033"));

        let err_503 =
            assess_error_page_title(LAB_WIDGET_URL, "503 Service Temporarily Unavailable")
                .expect("503 title assessed");
        assert_eq!(err_503.failure_kind, Some(ProbeFailureKind::ServerError));
        assert_eq!(err_503.status_code, Some(503));
        assert!(!err_503.detail.contains("1033"));

        let err_504 = assess_error_page_title(LAB_WIDGET_URL, "504 Gateway Time-out")
            .expect("504 title assessed");
        assert_eq!(err_504.failure_kind, Some(ProbeFailureKind::ServerError));
        assert_eq!(err_504.status_code, Some(504));
        assert!(!err_504.detail.contains("1033"));

        let err_522 = assess_error_page_title(
            LAB_WIDGET_URL,
            "lab.sonagi.space | 522: Connection timed out",
        )
        .expect("522 title assessed");
        assert_eq!(
            err_522.failure_kind,
            Some(ProbeFailureKind::CloudflareTunnelError)
        );
        assert_eq!(err_522.status_code, Some(522));

        let err_1033 = assess_error_page_title(
            LAB_WIDGET_URL,
            "Cloudflare Tunnel error | lab.sonagi.space | 1033",
        )
        .expect("1033 title assessed");
        assert_eq!(
            err_1033.failure_kind,
            Some(ProbeFailureKind::CloudflareTunnelError)
        );
        assert_eq!(err_1033.status_code, Some(530));
        assert!(err_1033.detail.contains("1033"));

        for normal_title in [
            "",
            "SONAGI LAB — 내부 전용 관문 · 도메인 디렉터리",
            "Sonagi Desktop Widget",
            "My Dashboard",
        ] {
            assert!(
                !is_error_page_title(normal_title),
                "{normal_title} must NOT be detected as error page title"
            );
        }

        for err_url in [
            "chrome-error://chromewebdata/",
            "edge-error://edgewebdata/",
            "about:neterror?e=dnsNotFound",
        ] {
            assert!(is_webview_error_url(err_url));
        }
        assert!(!is_webview_error_url(LAB_WIDGET_URL));
        assert!(!is_webview_error_url(fallback_url()));
        assert!(!is_webview_error_url(local_index_url()));
    }

    #[test]
    fn local_page_classification_distinguishes_index_and_fallback() {
        assert!(is_local_index_page(local_index_url()));
        assert!(is_local_index_page("http://tauri.localhost/"));
        assert!(!is_local_index_page(fallback_url()));
        assert!(!is_local_index_page(LAB_WIDGET_URL));

        assert!(is_local_fallback_page(fallback_url()));
        assert!(is_local_fallback_page("tauri://localhost/fallback.html"));
        assert!(!is_local_fallback_page(local_index_url()));
        assert!(!is_local_fallback_page(LAB_WIDGET_URL));
    }

    #[test]
    fn probe_http_200_dashboard_mentioning_cloudflare_error_1033_passes() {
        let html = r#"<!DOCTYPE html>
<html lang="ko">
<head><title>SONAGI LAB — Ops Tracker</title></head>
<body>
  <main>
    <h1>Tasks</h1>
    <ul>
      <li>Fix Cloudflare Error 1033 on Windows boot</li>
      <li>Verify Cloudflare Tunnel error auto-recovery after sleep</li>
      <li>Check ray id logging in nginx</li>
    </ul>
  </main>
</body>
</html>"#;
        let result = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/html; charset=utf-8"),
            Some("openresty"),
            html,
        );
        assert!(
            result.healthy,
            "non-Cloudflare HTTP 200 dashboard mentioning Cloudflare Error 1033 must pass"
        );
        assert_eq!(result.status_code, Some(200));
        assert_eq!(result.failure_kind, None);

        // Strict DOM/title markers still trigger rejection on HTTP 200 regardless of Server header.
        let strict_dom = r#"<!DOCTYPE html><html><head><title>Error</title></head><body><div id="cf-error-details">Error 1033</div></body></html>"#;
        let rejected = evaluate_http_probe(
            LAB_WIDGET_URL,
            200,
            Some("text/html; charset=utf-8"),
            Some("openresty"),
            strict_dom,
        );
        assert!(!rejected.healthy);
        assert_eq!(
            rejected.failure_kind,
            Some(ProbeFailureKind::CloudflareTunnelError)
        );
    }

    #[test]
    fn trusted_lab_origin_guard_allows_only_strict_https_lab_origin() {
        for allowed in [
            LAB_HOME_URL,
            LAB_WIDGET_URL,
            "https://lab.sonagi.space/cockpit?tab=reminders",
            "https://lab.sonagi.space:443/?widget=1",
            "https://LAB.SONAGI.SPACE/?widget=1",
        ] {
            assert!(
                is_trusted_lab_origin(allowed),
                "{allowed} must be trusted lab origin"
            );
        }

        for rejected in [
            "",
            "not a url",
            "http://lab.sonagi.space",
            "http://lab.sonagi.space/?widget=1",
            "https://evil.com",
            "https://evil.com/?widget=1",
            "https://lab.sonagi.space.evil.com",
            "https://lab.sonagi.space.evil.com/?widget=1",
            "https://sub.lab.sonagi.space/?widget=1",
            "https://lab.sonagi.space:8443",
            "https://lab.sonagi.space:8443/?widget=1",
            "https://user@lab.sonagi.space/?widget=1",
            "https://user:pass@lab.sonagi.space/?widget=1",
            "https://lab.sonagi.space@evil.com/?widget=1",
            "https://lab.sonagi.space/\n",
            "http://tauri.localhost/index.html",
            "tauri://localhost/index.html",
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
        ] {
            assert!(
                !is_trusted_lab_origin(rejected),
                "{rejected} must NOT be trusted lab origin"
            );
        }
    }

    #[test]
    fn reminder_sanitization_strips_controls_normalizes_whitespace_and_rejects_blank_title() {
        let cleaned = sanitize_reminder_notification(
            "  회의\r\n\t시작   알림\0\x07\x1b\x7f\u{0085}  ",
            "  15:00   팀 미팅\t\r\n\r\n  회의실 B\0\x1b  \n\n",
        )
        .expect("valid reminder");
        assert_eq!(cleaned.title, "회의 시작 알림");
        assert_eq!(cleaned.body, "15:00 팀 미팅\n회의실 B");

        // Empty or whitespace/control-only body is allowed when title is valid.
        let empty_body = sanitize_reminder_notification("  리마인더  ", " \r\n\t\0 ")
            .expect("empty body is allowed");
        assert_eq!(empty_body.title, "리마인더");
        assert_eq!(empty_body.body, "");

        // Blank / whitespace-only / control-only titles are rejected.
        for blank in ["", "   ", "\r\n\t", "\0\x07\x1b\x7f\u{0085}\u{009b}"] {
            assert!(
                sanitize_reminder_notification(blank, "body").is_err(),
                "{blank:?} must be rejected as blank title"
            );
        }
    }

    #[test]
    fn reminder_sanitization_caps_title_and_body_character_lengths() {
        let ascii_title = "a".repeat(200);
        let ascii_body = "b".repeat(500);
        let ascii = sanitize_reminder_notification(&ascii_title, &ascii_body)
            .expect("ascii payload capped");
        assert_eq!(ascii.title.chars().count(), REMINDER_TITLE_MAX_CHARS);
        assert_eq!(ascii.body.chars().count(), REMINDER_BODY_MAX_CHARS);

        // Multi-byte UTF-8 characters (Hangul & emoji) cap cleanly on char boundaries.
        let unicode_title = format!("{}🔔", "가".repeat(150));
        let unicode_body = format!("{}💧", "나".repeat(350));
        let unicode = sanitize_reminder_notification(&unicode_title, &unicode_body)
            .expect("unicode payload capped");
        assert_eq!(unicode.title.chars().count(), REMINDER_TITLE_MAX_CHARS);
        assert_eq!(unicode.body.chars().count(), REMINDER_BODY_MAX_CHARS);
        assert_eq!(unicode.title, "가".repeat(REMINDER_TITLE_MAX_CHARS));
        assert_eq!(unicode.body, "나".repeat(REMINDER_BODY_MAX_CHARS));

        // Truncating right on a space trims trailing whitespace cleanly.
        let boundary_title = format!("{} tail", "x".repeat(REMINDER_TITLE_MAX_CHARS - 1));
        let boundary_body = format!("{} tail", "y".repeat(REMINDER_BODY_MAX_CHARS - 1));
        let boundary = sanitize_reminder_notification(&boundary_title, &boundary_body)
            .expect("boundary payload capped");
        assert_eq!(boundary.title, "x".repeat(REMINDER_TITLE_MAX_CHARS - 1));
        assert_eq!(boundary.body, "y".repeat(REMINDER_BODY_MAX_CHARS - 1));
    }

    #[test]
    fn reminder_rate_limiter_enforces_sliding_window_and_recovers() {
        let mut limiter = NotificationRateLimiter::default();
        let t0 = Instant::now();

        assert_eq!(limiter.remaining(t0), REMINDER_RATE_LIMIT_MAX);

        // First 6 at t0 and next 6 at t0 + 30s fill the 12-per-60s window.
        for _ in 0..6 {
            assert!(limiter.check_and_record(t0));
        }
        let t30 = t0 + Duration::from_secs(30);
        assert_eq!(limiter.remaining(t30), 6);
        for _ in 0..6 {
            assert!(limiter.check_and_record(t30));
        }
        assert_eq!(limiter.remaining(t30), 0);

        // Excess calls inside the window are rejected and do not extend the lockout.
        let t59 = t0 + Duration::from_secs(59);
        assert!(!limiter.check_and_record(t59));
        assert!(!limiter.check_and_record(t59));
        assert_eq!(limiter.remaining(t59), 0);

        // At t0 + 60s, the first 6 expire while the 6 from t0 + 30s remain active.
        let t60 = t0 + Duration::from_secs(60);
        assert_eq!(limiter.remaining(t60), 6);
        for _ in 0..6 {
            assert!(limiter.check_and_record(t60));
        }
        assert!(!limiter.check_and_record(t60));

        // At t0 + 90s, the 6 from t0 + 30s expire as well.
        let t90 = t0 + Duration::from_secs(90);
        assert_eq!(limiter.remaining(t90), 6);
        assert!(limiter.check_and_record(t90));

        // Non-monotonic timestamp (earlier than recorded events) does not panic or evict.
        let mut mono = NotificationRateLimiter::new(2, Duration::from_secs(60));
        assert!(mono.check_and_record(t30));
        assert_eq!(mono.remaining(t0), 1);

        // Zero-capacity limiter always denies without panicking.
        let mut zero = NotificationRateLimiter::new(0, Duration::from_secs(60));
        assert!(!zero.check_and_record(t0));
        assert_eq!(zero.remaining(t0), 0);
    }
}
