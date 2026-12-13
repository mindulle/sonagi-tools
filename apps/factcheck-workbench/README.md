# Fact-Check Workbench (`apps/factcheck-workbench`)

한국어 이중언어(Bilingual) DataAnnotation 평가 및 일상 팩트체크를 위한 **0% AI (Zero LLM) · Tailscale-OFF 호환 Level 1 + Level 2 공식 출처 검증 워크벤치**입니다.

- **0% AI / Zero LLM:** LLM, AI 요약, 번역 API를 일절 호출하지 않습니다.
- **무단 스크래핑 금지:** Google/Naver/Kakao HTML을 스크래핑하지 않고, 공식 Open API와 1st-party 브라우저 탭 링크만 사용합니다.
- **Tailscale-OFF / Public HTTPS 대응:** Cloudflare Workers + Static Assets로 구성되어 공개 HTTPS 도메인([https://check.sonagi.space](https://check.sonagi.space))에서 VPN/Tailscale 없이 즉시 사용할 수 있습니다.

---

## 기능 구성

### Level 1 — 키 없이 100% 즉시 동작하는 프론트엔드 워크벤치

- **통합 검색창 & 카테고리 프리셋:** `전체`, `장소·교통`, `법령·공공`, `한국사·국어`, `IT·글로벌`
- **1-Click 공식 사이트 탭 런처:**
  - Google 순수 웹 (`&udm=14`로 AI Overview 비활성화)
  - 네이버 지도, 카카오맵
  - 국가법령정보센터 (`law.go.kr`)
  - 국립국어원 표준국어대사전 (`kdict.korean.go.kr/standard`)
  - 한국민족문화대백과사전 (`encykorea.aks.ac.kr`)
  - 위키백과 (KO / EN)
- **AI-Free 평가 루틴 사이드 패널 (100% 클라이언트 결정론적 JS):**
  - **제약조건 체크리스트 (A vs B):** 최대 6개 편집 가능 제약행, `미확인 → 지킴 → 위반` 토글
  - **결정론적 형식 카운터:** 공백 포함/제외 글자수, 단어, 한/영 문장, 불릿(`- `, `* `, `1. `), 문단 실시간 계산
  - **English Rationale Reference Card (View-only):** 4-step 공식(`Conclusion → Instruction check → Accuracy → Naturalness`) 및 오류 유형별 참고 표현표

### Level 2 — Cloudflare Worker 공식 Open API 프록시 (`/api/*`)

모든 `/api/*` 응답은 `Cache-Control: no-store`로 반환되며 시크릿을 노출하지 않습니다.

| 엔드포인트                                                   | 공식 출처                                                          | API 키 필요 여부                           |
| ------------------------------------------------------------ | ------------------------------------------------------------------ | ------------------------------------------ |
| `GET /api/health`                                            | 프로바이더 설정 상태 및 Quota Guard 여부                           | 불필요                                     |
| `GET /api/wiki?q=...&lang=ko\|en`                            | Wikipedia REST Summary + MediaWiki Search/Extlinks                 | **불필요 (즉시 LIVE)**                     |
| `GET /api/kakao-local?q=...`                                 | 카카오 로컬 키워드 검색 API                                        | `KAKAO_REST_API_KEY`                       |
| `GET /api/naver-search?q=...&type=local\|encyc\|webkr`       | 네이버 검색 Open API                                               | `NAVER_CLIENT_ID`, `NAVER_CLIENT_SECRET`   |
| `GET /api/law?q=...`                                         | 법제처 국가법령정보센터 DRF Open API                               | `LAW_OC`                                   |
| `GET /api/stdict?q=...`                                      | 국립국어원 표준국어대사전 Open API                                 | `STDICT_API_KEY`                           |
| `GET /api/search?q=...&preset=all\|place\|law\|korean\|tech` | 프리셋별 병렬 통합 조회 (`Promise.allSettled` + 5초 타임아웃 격리) | 설정된 키만 LIVE, 미설정 시 공식 링크 폴백 |

---

## 무료 공식 API 키 발급 안내

키를 설정하지 않아도 **Level 1 전체 + Wikipedia Level 2**는 즉시 동작합니다. 필요한 공식 API만 선택적으로 발급해 추가하세요.

1. **카카오 로컬 API (`KAKAO_REST_API_KEY`)**
   - 발급처: [Kakao Developers](https://developers.kakao.com)
   - 애플리케이션 생성 → **앱 키 → REST API 키** 복사 → 제품 설정에서 **카카오맵(로컬) 활성화**
2. **국가법령정보센터 Open API (`LAW_OC`)**
   - 발급처: [국가법령정보 공동활용 (open.law.go.kr)](https://open.law.go.kr)
   - 회원가입 후 Open API 신청 → 승인된 **이메일 아이디(`@` 앞부분)** 를 `LAW_OC` 값으로 설정
3. **국립국어원 표준국어대사전 API (`STDICT_API_KEY`)**
   - 발급처: [표준국어대사전 Open API](https://kdict.korean.go.kr/standard/openapi/openApiInfo.do)
   - 로그인 후 API 키 발급 신청 → 즉시 발급된 인증키 복사
4. **네이버 Open API (`NAVER_CLIENT_ID`, `NAVER_CLIENT_SECRET`) — 선택**
   - 발급처: [Naver Developers](https://developers.naver.com)
   - 애플리케이션 등록 → 사용 API에서 **검색** 선택 → Client ID / Client Secret 복사
5. **Quota Guard (`WORKBENCH_ACCESS_KEY`) — 공개 배포 시 권장**
   - 임의의 긴 비밀 문자열을 설정하면 `/api/health`를 제외한 모든 `/api/*` 요청에 `X-Workbench-Key` 헤더가 필수가 됩니다.
   - 브라우저 UI에서 `401` 수신 시 상단 배너에 키를 입력하면 `localStorage`에 저장되어 자동 전송됩니다.

---

## 로컬 개발 및 테스트

```bash
# 1. 환경 변수 템플릿 복사 (선택 — 키 없이도 즉시 실행 가능)
cp apps/factcheck-workbench/.dev.vars.example apps/factcheck-workbench/.dev.vars

# 2. 로컬 Cloudflare Worker + Static Assets 실행
pnpm --filter @sonagi-tools/factcheck-workbench dev
# -> http://localhost:8787

# 3. 단위 테스트 및 타입체크
pnpm --filter @sonagi-tools/factcheck-workbench typecheck
pnpm --filter @sonagi-tools/factcheck-workbench test
```

---

## Cloudflare Workers 배포 (Public HTTPS / Tailscale-OFF)

- **프로덕션 URL:** [https://check.sonagi.space](https://check.sonagi.space)
- **커스텀 도메인 설정:** `apps/factcheck-workbench/wrangler.jsonc`의 `routes`에 `check.sonagi.space` (`custom_domain: true`)가 선언되어 있어 `wrangler deploy` 시 자동으로 연결됩니다.

```bash
cd apps/factcheck-workbench

# 배포 (커스텀 도메인 check.sonagi.space 포함)
wrangler deploy

# 선택적 공식 API 키 및 Quota Guard 시크릿 등록 (필요한 항목만 실행)
wrangler secret put KAKAO_REST_API_KEY
wrangler secret put LAW_OC
wrangler secret put STDICT_API_KEY
wrangler secret put NAVER_CLIENT_ID
wrangler secret put NAVER_CLIENT_SECRET
wrangler secret put WORKBENCH_ACCESS_KEY
```

등록된 시크릿 목록은 `wrangler secret list`로 확인할 수 있으며, 키를 등록하지 않아도 **Level 1 전체 + Wikipedia Level 2 (`/api/wiki`)** 는 즉시 동작합니다.
