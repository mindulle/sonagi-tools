# Sonagi Desktop Widget

Windows 바탕화면에 고정해 쓰는 초경량 Tauri v2 데스크톱 위젯입니다. Rust + WebView2만 사용하며 별도 프런트엔드 번들러가 없습니다.

첫 실행 시 외부 네트워크 요청이나 로그인 없이 바로 동작하는 **로컬 위젯 모드**(시계·날짜, 빠른 할 일)로 열리며, 원할 때 개인 `https://` 웹 대시보드(예: `https://lab.sonagi.space/?widget=1`)를 연결해 바탕화면에 고정할 수 있습니다.

## 다운로드

### Microsoft Store (비공개 배포)

- Store ID: `9NRNH2VS1T4N`
- Package Identity Name: `MindulleStudio.SonagiDesktopWidget`
- Publisher: `CN=709222DB-D503-41EE-8284-D8796D091F2D`
- Publisher Display Name: `Mindulle Studio`

### GitHub Releases

`desktop-widget-v*` 태그로 배포된 릴리스에서 아래 파일을 내려받을 수 있습니다.

- `sonagi-desktop-widget-0.2.0.0-x64.msix` — Microsoft Store 업로드용 unsigned MSIX 패키지
- `sonagi-desktop-widget-x64-setup.exe` — NSIS 설치 관리자(현재 사용자 설치, 관리자 권한 불필요)
- `sonagi-desktop-widget.exe` — 설치 없이 바로 실행하는 포터블 실행 파일
- `app-icon-300x300.png` — Partner Center 스토어 등록용 300x300 아이콘
- `SHA256SUMS.txt` — 위 파일들의 SHA-256 체크섬

### GitHub Actions Artifacts (개발·PR 빌드)

1. GitHub Actions의 `Sonagi Desktop Widget (Windows)` 워크플로를 엽니다.
2. 최신 실행의 Artifacts에서 `sonagi-desktop-widget-windows`를 내려받습니다.
3. 압축을 풀면 포터블 `.exe`, NSIS 설치 관리자, `sonagi-desktop-widget-0.2.0.0-x64.msix`, `app-icon-300x300.png`가 들어 있습니다.

### 첫 실행 시 SmartScreen 안내 (GitHub 직접 배포본)

Microsoft Store 외 경로에서 받은 서명되지 않은 로컬 빌드는 Windows SmartScreen 경고가 뜰 수 있습니다. 한 번만 `추가 정보` → `실행`을 누르면 됩니다.

## 사용 모드

### 1. 내장 로컬 위젯 모드 (기본값)

`state.json`의 `custom_url`이 비어 있는 첫 실행 상태에서는 어떤 외부 네트워크 요청도 보내지 않고 내장 `ui/index.html`을 바로 표시합니다.

- **오늘 시계 · 날짜**: 로컬 시간·날짜·UTC 오프셋을 1초 단위로 표시합니다.
- **빠른 할 일**: 추가/완료 토글/삭제/완료 항목 정리를 지원하며 WebView2 `localStorage`에만 저장됩니다. (`innerHTML` 미사용)
- **웹 대시보드 연결**: `https://` URL만 허용(예: `https://lab.sonagi.space/?widget=1`)하며 `http://`, `javascript:`, `file:`, `data:` 등은 거부합니다.

### 2. 커스텀 HTTPS 대시보드 모드 + 자동 복구 대기 화면

- `custom_url`이 저장되어 있으면 시작 시 내장 대기 화면(`ui/fallback.html`)을 먼저 열고, Rust 측에서 새 HTTP 클라이언트(keep-alive 미사용, 캐시 우회)로 대상 URL의 실제 `HTTP 200` + 정상 HTML 응답(Cloudflare Tunnel `HTTP 530 / Error 1033`, `5xx`, 비HTML 응답 제외)을 검증한 뒤 WebView로 전환합니다.
- 부팅 직후 Tailscale Split DNS가 아직 활성화되지 않았거나 절전 모드 해제(`WM_POWERBROADCAST`) 직후 일시적으로 연결이 끊긴 경우, 에러 페이지에 멈추지 않고 `Tailscale 연결 대기 중...` 화면에서 2초 → 3초 → 최대 5초 간격으로 영구히 자동 재시도하여 정상화되는 즉시 위젯을 로드합니다.
- 대기 화면에서는 다음 두 버튼을 제공합니다.
  - `지금 다시 시도` — 백오프를 초기화하고 즉시 연결을 다시 확인합니다.
  - `로컬 모드로 전환 (URL 변경)` — 자동 재시도를 중단하고 저장된 URL을 유지한 채 로컬 화면으로 돌아갑니다.

## 트레이 메뉴

트레이 아이콘은 `THE SINGLE SEED` 모노크롬/골드 아이콘입니다. 왼쪽 클릭으로 위젯을 표시/숨기고, 오른쪽 클릭 메뉴에서 다음을 실행합니다. (컬러 이모지 없음)

- `위젯 표시 / 숨기기`
- `입력용 앞으로 가져오기 (항상 위 토글)`
- `창 위치 잠금 / 이동 허용`
- `새로고침`
- `창 위치 초기화`
- `대시보드 URL 설정 / 로컬 모드` — 저장된 URL을 유지한 채 내장 로컬 화면으로 복귀합니다.
- `브라우저에서 열기` — 저장된 `custom_url`이 있을 때만 활성화되며 시스템 기본 브라우저로 엽니다.
- `Windows 시작 시 자동 실행` (포터블/NSIS) — `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`만 사용하므로 관리자 권한이 필요 없습니다.
- `Windows 시작 시 자동 실행 (설정 열기)` (MSIX 패키지) — 레지스트리를 직접 수정하지 않고 Windows 설정(`ms-settings:startupapps`)을 열어 선언된 `<desktop:StartupTask>`를 사용자가 직접 켜고 끌 수 있습니다.
- `종료`

## 창 동작과 데스크톱 고정 방식

- 프레임 없는 창(`decorations: false`), 작업 표시줄 제외(`skip_taskbar: true`), 최소 `340x480`, 기본 `400x760`입니다.
- 첫 실행 위치는 주 모니터 작업 영역 오른쪽 위, 여백 24px입니다.
- 상단 32px 헤더(`data-tauri-drag-region`)를 드래그하면 창이 이동합니다. `창 위치 잠금 / 이동 허용`을 켜면 드래그와 리사이즈가 막힙니다.
- 창 위치·크기와 `pinned_to_desktop`, `always_on_top`, `locked`, `autostart`, `custom_url` 설정은 `%APPDATA%\SonagiDesktopWidget\state.json`에 저장됩니다. v0.1.0의 기존 `state.json`(`custom_url` 없음)도 자동으로 `custom_url: null` 기본값으로 호환됩니다.
- 위치·크기는 DPI 스케일을 반영한 논리 픽셀 단위로 저장·복원됩니다.
- 기본 모드는 바탕화면 수준 고정입니다. Windows 11 24H2 이상에서 `WorkerW` 재부모화는 WebView2 키보드·IME 입력(특히 한글 조합)을 깨뜨리므로 사용하지 않습니다. 대신 `WS_EX_TOOLWINDOW` + `HWND_BOTTOM` + `WM_WINDOWPOSCHANGING` Z-순서 클램프 + `Win+D` 최소화 감지 시 `SW_RESTORE` 복원을 사용합니다.

## 보안

- **로컬 전용 IPC 가드**: 노출되는 Tauri IPC 명령은 `get_widget_config`, `get_recovery_status`, `set_dashboard_url`, `open_local_mode`, `retry_dashboard_url` 5개로 최소화되어 있으며, 모든 명령은 호출 WebView의 출처가 `tauri://localhost` 또는 `http(s)://tauri.localhost` 내장 페이지인지 검증합니다.
- **Tauri Capability 분리**: `capabilities/default.json`은 `local: true`만 허용하고, `capabilities/remote.json`은 `https://lab.sonagi.space/*`에 대해 헤더 드래그(`core:window:allow-start-dragging`, `core:window:allow-internal-toggle-maximize`)만 부여합니다.
- **엄격한 URL/탐색 정책**: WebView 내 탐색은 내장 로컬 페이지(`index.html`, `fallback.html`), `https://lab.sonagi.space`, 그리고 사용자가 저장한 `custom_url`과 동일한 `https://` 출처만 허용합니다. 다른 `https://` 링크는 시스템 기본 브라우저로 열며 `http://`, `javascript:`, `file:`, `data:`는 항상 거부합니다.
- **CSP / XSS 방지**: `script-src 'self'`로 인라인 스크립트를 차단하며, 모든 로컬 UI는 외부 CDN·컬러 이모지·`innerHTML` 없이 작성되어 있습니다.
- **MSIX 자동 실행 준수**: `GetCurrentPackageFullName`으로 MSIX 패키지 환경을 감지하면 `HKCU\...\Run` 레지스트리에 절대 쓰지 않고 `<desktop:StartupTask Enabled="false">` + `ms-settings:startupapps` 안내로 동작합니다.

## Microsoft Store 제출 안내 (Private Audience + runFullTrust)

### Partner Center 제출 절차

1. Microsoft Partner Center에서 **Sonagi Desktop Widget** (`9NRNH2VS1T4N`)의 새 Submission을 생성합니다.
2. **Pricing and availability** → Visibility에서 **Private audience**를 선택해 본인/지정 테스트 그룹에만 배포되도록 설정합니다.
3. **Packages**에 `sonagi-desktop-widget-0.2.0.0-x64.msix`(unsigned)를 업로드합니다. Microsoft Store가 인증 과정에서 자동으로 코드 서명을 수행합니다.
4. **Store listings**의 앱 아이콘에 `msix/store-listing/app-icon-300x300.png`(300x300)를 업로드합니다.
5. **Submission options → Notes for certification**에 아래 영문 안내문을 붙여 넣습니다.

### Notes for certification (복사해서 사용)

```text
This app is a lightweight Windows desktop utility widget built with Tauri v2 (Rust + WebView2) and packaged as a full-trust desktop bridge MSIX.

Why runFullTrust is required:
- Uses Win32 window-management APIs (WS_EX_TOOLWINDOW, HWND_BOTTOM Z-order clamping, WM_WINDOWPOSCHANGING, and Show Desktop restore) to pin the frameless widget behind regular windows without breaking Korean IME input.
- Provides a system tray icon and window position persistence under %APPDATA%\SonagiDesktopWidget\state.json.
- Detects packaged execution via GetCurrentPackageFullName and never writes to HKCU\Software\Microsoft\Windows\CurrentVersion\Run; startup behavior is declared strictly via windows.startupTask (Enabled="false" by default) and links to ms-settings:startupapps.

How to test without any account or network:
1. Launch Sonagi Desktop Widget. It opens directly in offline Local Mode with zero login or external network calls.
2. Verify the live Clock & Date card updates every second.
3. Add, toggle, and delete items in the Quick Tasks card (persisted locally).
4. Optionally enter any valid https:// URL in the Web Dashboard card to pin it, or right-click the system tray icon and choose "대시보드 URL 설정 / 로컬 모드" to return to Local Mode anytime.
```

## 로컬 조사·빌드

```powershell
cd apps/sonagi-desktop-widget/src-tauri

# 순수 로직 단위 테스트 (빠름)
cargo test --lib --no-default-features

# 전체 테스트 + clippy (Windows)
cargo test
cargo clippy --all-targets -- -D warnings

# NSIS 설치 관리자와 포터블 .exe 빌드
cd ..
npx --yes @tauri-apps/cli@^2 build --bundles nsis

# unsigned MSIX 패키징 및 검증 (Windows SDK makeappx.exe 필요)
pwsh -File msix/pack-msix.ps1
```

## 릴리스

`desktop-widget-v*` 태그(예: `desktop-widget-v0.2.0`)를 푸시하면 `.github/workflows/release-desktop-widget.yml`이 자동으로 실행됩니다.

1. `windows-latest`에서 테스트·clippy·NSIS 빌드·unsigned MSIX 패키징 및 검증을 실행합니다.
2. 포터블 `.exe`, NSIS 설치 관리자, `sonagi-desktop-widget-0.2.0.0-x64.msix`, `app-icon-300x300.png`를 스테이징하고 `SHA256SUMS.txt`를 생성합니다.
3. `sonagi-desktop-widget-windows` Artifact를 업로드하고 `make_latest: false`로 GitHub Release를 발행합니다(CLI의 `Latest` 릴리스는 변경하지 않습니다).
