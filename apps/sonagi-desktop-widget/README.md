# SONAGI Desktop Widget

`lab.sonagi.space/?widget=1`을 Windows 바탕화면에 고정해 쓰는 초경량 Tauri v2 데스크톱 위젯입니다. Rust + WebView2만 사용하며 별도 프런트엔드 번들러가 없습니다.

## 다운로드

### GitHub Releases (권장)

`desktop-widget-v*` 태그로 배포된 릴리스에서 아래 파일을 바로 내려받을 수 있습니다.

- `sonagi-desktop-widget-x64-setup.exe` — NSIS 설치 관리자(현재 사용자 설치, 관리자 권한 불필요)
- `sonagi-desktop-widget.exe` — 설치 없이 바로 실행하는 포터블 실행 파일
- `SHA256SUMS.txt` — 위 두 파일의 SHA-256 체크섬

### GitHub Actions Artifacts (개발·PR 빌드)

1. GitHub Actions의 `Sonagi Desktop Widget (Windows)` 워크플로를 엽니다.
2. 최신 실행의 Artifacts에서 `sonagi-desktop-widget-windows`를 내려받습니다.
3. 압축을 풀면 두 파일이 들어 있습니다.
   - `Sonagi Desktop Widget_0.1.0_x64-setup.exe` — NSIS 설치 관리자(현재 사용자 설치, 관리자 권한 불필요)
   - `sonagi-desktop-widget.exe` — 설치 없이 바로 실행하는 포터블 실행 파일

### 첫 실행 시 SmartScreen 안내

서명되지 않은 로컬 빌드이므로 Windows SmartScreen이 "PC가 보호되었습니다" 창을 띄울 수 있습니다. 한 번만 `추가 정보` → `실행`을 누르면 됩니다.

## 사용 전 준비

`lab.sonagi.space`는 Tailscale 내부망에서만 접근할 수 있습니다. Windows에도 Tailscale이 로그인되어 있고 `lab.sonagi.space`에 연결되어 있어야 합니다. 네트워크나 Tailscale이 꺼져 있으면 위젯이 내장 오프라인 페이지를 보여주며, `다시 연결` 버튼으로 재시도할 수 있습니다.

## 토큰 입력

처음 한 번만 위젯의 `소유자 토큰 입력` 칸에 Bearer 토큰을 넣고 `연결`을 누르면 됩니다. 토큰은 WebView2의 `localStorage`에만 저장되며 앱 코드·저장소·CI에는 어떤 토큰도 하드코딩되어 있지 않습니다. 토큰을 바꾸려면 `연결 해제` 후 다시 입력하세요.

## 트레이 메뉴

트레이 아이콘은 `THE SINGLE SEED` 모노크롬 아이콘입니다. 왼쪽 클릭으로 위젯을 표시/숨기고, 오른쪽 클릭 메뉴에서 다음을 실행합니다. (컬러 이모지 없음)

- `위젯 표시 / 숨기기`
- `입력용 앞으로 가져오기 (항상 위 토글)`
- `창 위치 잠금 / 이동 허용`
- `새로고침`
- `브라우저에서 Lab 열기` — `https://lab.sonagi.space/`
- `Windows 시작 시 자동 실행` — `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`만 사용하므로 관리자 권한이 필요 없습니다.
- `종료`

## 창 동작과 데스크톱 고정 방식

- 프레임 없는 창(`decorations: false`), 작업 표시줄 제외(`skip_taskbar: true`), 최소 `340×480`, 기본 `400×760`입니다.
- 첫 실행 위치는 주 모니터 작업 영역 오른쪽 위, 여백 24px입니다.
- 상단 32px 헤더(`data-tauri-drag-region`)를 드래그하면 창이 이동합니다. `창 위치 잠금 / 이동 허용`을 켜면 드래그와 리사이즈가 막힙니다.
- 창 위치·크기와 `pinned_to_desktop`, `always_on_top`, `locked`, `autostart` 설정은 `%APPDATA%\SonagiDesktopWidget\state.json`에 저장됩니다. 위치·크기는 DPI 스케일을 반영한 논리 픽셀 단위로 저장·복원됩니다.
- 기본 모드는 바탕화면 수준 고정입니다. Windows 11 24H2 이상에서 `WorkerW` 재부모화는 WebView2 키보드·IME 입력(특히 한글 조합)을 깨뜨리므로 사용하지 않습니다. 대신 `WS_EX_TOOLWINDOW`(Alt+Tab·작업 표시줄에서 제외) + `HWND_BOTTOM` + `WM_WINDOWPOSCHANGING` Z-순서 클램프 + `Win+D` 최소화 감지 시 `SW_RESTORE` 복원을 사용합니다. 이 방식은 한글 IME 입력이 정상 동작하면서 평소에는 일반 앱 뒤에 고정됩니다.
- 입력이 필요할 때는 트레이 메뉴 `입력용 앞으로 가져오기 (항상 위 토글)`로 `always_on_top`을 켜면 앞으로 올라와 한글 입력을 그대로 쓸 수 있습니다. 다시 끄면 바탕화면 고정으로 돌아갑니다.

## 보안

- WebView 내 탐색은 `https://lab.sonagi.space`와 내장된 로컬 `fallback.html`만 허용합니다.
- `https://fava.lab.sonagi.space`, `https://wiki.lab.sonagi.space`, `https://lab.sonagi.space/` 등 외부 `https`/`http` 링크(`target="_blank"` 포함)는 `tauri-plugin-opener`로 시스템 기본 브라우저에서 엽니다. `javascript:`, `file:`, `data:` 등 스킴과 로컬 Tauri 자산 출처는 거부합니다.
- `http://`, `javascript:`, `file:` 및 알 수 없는 출처는 거부합니다.
- Tauri capability는 메인 창의 헤더 드래그에 필요한 `core:window:allow-start-dragging`과 `core:window:allow-internal-toggle-maximize`만 부여하며, 원격 출처는 `https://lab.sonagi.space/*`로 제한합니다.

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
```

CI(`.github/workflows/sonagi-desktop-widget.yml`)는 `windows-latest`에서 같은 테스트·clippy·빌드를 실행하고 `.exe`와 NSIS 설치 관리자를 Artifact로 올립니다.

## 릴리스

`desktop-widget-v*` 태그(예: `desktop-widget-v0.1.0`)를 푸시하면 `.github/workflows/release-desktop-widget.yml`이 자동으로 실행됩니다.

1. `windows-latest`에서 테스트·clippy·NSIS 빌드를 실행합니다.
2. 바이너리를 공백 없는 파일명(`sonagi-desktop-widget.exe`, `sonagi-desktop-widget-x64-setup.exe`)으로 스테이징하고 `SHA256SUMS.txt`를 생성합니다.
3. `sonagi-desktop-widget-windows` Artifact를 업로드하고, `make_latest: false`로 GitHub Release를 발행합니다(CLI의 `Latest` 릴리스는 변경하지 않습니다).

```bash
git tag desktop-widget-v0.1.0
git push origin desktop-widget-v0.1.0
```
