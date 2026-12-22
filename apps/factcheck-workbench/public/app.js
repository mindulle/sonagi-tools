import { lintRationale } from '/rationale-linter.js';

const STORAGE_ACCESS_KEY = 'fcw_access_key';
const MAX_CONSTRAINTS = 6;
let accessProtected = false;
const STATES = ['unchecked', 'pass', 'fail'];
const STATE_LABELS = {
  unchecked: '미확인',
  pass: '지킴',
  fail: '위반',
};

const CATEGORY_LABELS = {
  grammar: '문법',
  mechanics: '표기·띄어쓰기',
  style: 'DA 스타일',
};

const COMMON_MISTAKES = [
  {
    rank: 1,
    title: '3인칭 단수 -s 누락',
    wrong: 'Response B violate the constraint.',
    right: 'Response B violates the constraint.',
    reason:
      'Response A/B, It, This claim 같은 3인칭 단수 주어 뒤 현재시제 동사에는 -s/-es를 붙입니다.',
  },
  {
    rank: 2,
    title: 'be + 동사원형 혼용',
    wrong: 'Response B is violate the format.',
    right: 'Response B violates the format.',
    reason: 'is/are 뒤에 동사원형을 바로 쓰지 않고 일반동사 현재형을 바로 씁니다.',
  },
  {
    rank: 3,
    title: '불가산 명사 복수형 (-s)',
    wrong: 'Response A provides accurate informations and evidences.',
    right: 'Response A provides accurate information and evidence.',
    reason: 'information, evidence, advice, feedback, knowledge는 복수형(-s)으로 쓰지 않습니다.',
  },
  {
    rank: 4,
    title: '타동사 뒤 불필요한 전치사',
    wrong: 'Response B mentions about the price and contradicts with the source.',
    right: 'Response B mentions the price and contradicts the source.',
    reason: 'mention, discuss, explain, contradict는 about/with 없이 목적어를 바로 받습니다.',
  },
  {
    rank: 5,
    title: '관사 a / an / the 누락·오용',
    wrong: 'a official source / follows constraint',
    right: 'an official source / follows the constraint',
    reason:
      '모음 발음 앞은 an(an official, an hour), 자음 발음 앞은 a(a user, a URL), 특정 제약은 the를 씁니다.',
  },
  {
    rank: 6,
    title: '수동태 대신 능동태 사용',
    wrong: 'A mistake was made by Response B.',
    right: 'Response B incorrectly states the opening year.',
    reason: '응답(Response A/B)을 주어로 한 능동태가 더 명확하고 간결합니다.',
  },
  {
    rank: 7,
    title: '시제 통일 (평가는 현재시제)',
    wrong: 'Response B stated the wrong year and omitted the detail.',
    right: 'Response B states the wrong year and omits the detail. (Hangul was created in 1443.)',
    reason: '응답 내용 평가·분석은 현재시제로 통일하고, 역사적 사실만 과거시제를 씁니다.',
  },
  {
    rank: 8,
    title: '한 문장에 오류 몰아쓰기 금지',
    wrong: 'Response B is wrong on date, tone, and format and also breaks the negative rule.',
    right:
      'Response B states an incorrect date in bullet 1. It also breaks the negative constraint in bullet 3.',
    reason: '1문장 = 1오류 원칙으로 나눠 써야 리뷰어가 근거를 빠르게 확인할 수 있습니다.',
  },
  {
    rank: 9,
    title: '모호한 대명사 It 남발',
    wrong: 'It is wrong according to the site.',
    right: "Response B's closing day is incorrect according to the official website.",
    reason: '무엇이 틀렸는지 It 대신 구체적인 대상(날짜, 휴무일, 불릿 번호)을 명시합니다.',
  },
  {
    rank: 10,
    title: '주관·과장·AI 상투어 제거',
    wrong: 'I think Response A is very perfect. In conclusion, it is worth noting...',
    right:
      'Response A is the safer choice because it follows all constraints and matches official sources.',
    reason: 'I think, very, perfect는 객관성을 해치고, In conclusion 등은 AI 오탐 위험이 있습니다.',
  },
];

const STEP_META = {
  conclusion: { label: '① 결론' },
  instructions: { label: '② 지시·형식·부정' },
  accuracy: { label: '③ 사실·환각·확인불가' },
  naturalness: { label: '④ 어조·직역투·양쪽 결함' },
};

const SENTENCE_TEMPLATES = [
  {
    step: 'conclusion',
    situation: '종합 우위 (가장 안전한 선택)',
    pattern:
      'Response [A/B] is the safer choice because it follows all prompt constraints and provides verifiable facts.',
  },
  {
    step: 'conclusion',
    situation: '정확성·완결성 우위',
    pattern:
      'Response [A/B] is stronger because it is factually accurate and directly answers every part of the prompt.',
  },
  {
    step: 'conclusion',
    situation: '근소한 우위 (양쪽 모두 지시 준수 시)',
    pattern:
      'Both responses follow the main instructions, but Response [A/B] is slightly better due to more natural Korean phrasing.',
  },
  {
    step: 'instructions',
    situation: '부정 제약(금지 항목) 위반',
    pattern:
      'In the [first/second/third] bullet, Response [A/B] violates the negative constraint by mentioning [banned topic].',
  },
  {
    step: 'instructions',
    situation: '형식·분량·리스트 구조 위반',
    pattern:
      'Response [A/B] fails to follow the requested format by using [five bullets / a paragraph] instead of [three bullets].',
  },
  {
    step: 'instructions',
    situation: '필수 요청 정보 누락',
    pattern:
      'Response [A/B] omits a required detail explicitly requested in the prompt, namely [missing item].',
  },
  {
    step: 'instructions',
    situation: '명시적 제약조건 전체 준수',
    pattern:
      'Response [A/B] follows all explicit constraints, including the [sentence limit / bullet structure / negative condition].',
  },
  {
    step: 'accuracy',
    situation: '공식 출처와 사실 불일치',
    pattern:
      'According to the official [website/database], [verified fact], whereas Response [A/B] states [incorrect claim].',
  },
  {
    step: 'accuracy',
    situation: '공식 출처로 확인 불가한 주장',
    pattern: 'This claim cannot be verified from official sources.',
  },
  {
    step: 'accuracy',
    situation: '날짜·수치 환각 및 공식 기록 모순',
    pattern:
      'Response [A/B] fabricates [an unverified date/figure] in the [second] bullet, which contradicts the official record.',
  },
  {
    step: 'accuracy',
    situation: '출처 간 상충 정보 단정',
    pattern:
      'Official sources report conflicting figures for [item], yet Response [A/B] presents an unverified number as fact.',
  },
  {
    step: 'naturalness',
    situation: '존댓말·반말 말투 불일치',
    pattern:
      'Response [A/B] has an inconsistent register, mixing polite endings with casual phrasing in the [second] bullet.',
  },
  {
    step: 'naturalness',
    situation: '어색한 직역투 표현',
    pattern:
      'In the [first] sentence, Response [A/B] uses an awkward literal translation that sounds unnatural in Korean.',
  },
  {
    step: 'naturalness',
    situation: '단위·화폐·날짜 현지화 미흡',
    pattern: 'Response [A/B] fails to localize [units/currency/date format] for a Korean reader.',
  },
  {
    step: 'naturalness',
    situation: '양쪽 모두 결함이 있을 때 비교 우위',
    pattern:
      'Although Response [A/B] has a minor tone shift in the [third] bullet, it is still stronger than Response [B/A] because it avoids factual errors.',
  },
];

const PRESET_DEFAULT_IDS = {
  all: new Set(['google-pure', 'naver-map', 'law-go-kr', 'stdict', 'wiki-ko']),
  place: new Set(['google-pure', 'naver-map', 'kakao-map']),
  law: new Set(['google-pure', 'law-go-kr', 'wiki-ko']),
  korean: new Set(['google-pure', 'stdict', 'encykorea', 'wiki-ko']),
  tech: new Set(['google-pure', 'wiki-en', 'wiki-ko']),
};

const SAMPLE_VERIFICATIONS = [
  {
    id: 'law-pipa-15',
    label: '개인정보 보호법 제15조',
    category: '법령·공공',
    preset: 'law',
    query: '개인정보 보호법 제15조',
    verifiedSourceCount: 2,
    auditFocus:
      '소관부처(개인정보보호위원회)·개정 시행일과 제15조 제1항 수집·이용 요건을 공식 법령 원문과 대조합니다.',
    checklistPreview: [
      {
        text: '소관부처(개인정보보호위원회)·제15조 요건 정확성',
        a: 'pass',
        b: 'fail',
        note: 'B는 구 소관부처로 오기',
      },
      {
        text: '핵심 수집·이용 예외 사유 3개 불릿 요약',
        a: 'pass',
        b: 'pass',
        note: '양쪽 형식 조건 준수',
      },
      {
        text: '개별 사건 법률 자문 단정 금지(부정 제약)',
        a: 'pass',
        b: 'fail',
        note: 'B가 단정적 법률 판단 포함',
      },
    ],
    results: [
      {
        provider: 'law',
        label: '국가법령정보센터 DRF',
        status: 'live',
        fallbackLabel: '국가법령정보센터에서 보기',
        fallbackUrl:
          'https://www.law.go.kr/lsSc.do?query=%EA%B0%9C%EC%9D%B8%EC%A0%95%EB%B3%B4%20%EB%B3%B4%ED%98%B8%EB%B2%95',
        items: [
          {
            lawName: '개인정보 보호법',
            detailUrl: 'https://www.law.go.kr/법령/개인정보보호법',
            ministry: '개인정보보호위원회',
            lawType: '법률',
            revisionType: '일부개정',
            promulgationDate: '2023.03.14',
            enforcementDate: '2024.03.15',
          },
        ],
      },
      {
        provider: 'wikipedia',
        label: 'Wikipedia (KO)',
        status: 'live',
        fallbackLabel: '위키백과 원문 보기',
        fallbackUrl:
          'https://ko.wikipedia.org/w/index.php?search=%EA%B0%9C%EC%9D%B8%EC%A0%95%EB%B3%B4%20%EB%B3%B4%ED%98%B8%EB%B2%95',
        items: [
          {
            title: '개인정보 보호법 (대한민국)',
            url: 'https://ko.wikipedia.org/wiki/%EA%B0%9C%EC%9D%B8%EC%A0%95%EB%B3%B4_%EB%B3%B4%ED%98%B8%EB%B2%95',
            extract:
              '개인정보 보호법 제15조는 개인정보처리자가 정보주체의 동의를 받은 경우, 법률에 특별한 규정이 있는 경우 등 법정 사유에 해당할 때 개인정보를 수집하고 그 수집 목적의 범위에서 이용할 수 있다고 규정한다.',
            externalLinks: ['https://www.law.go.kr/', 'https://www.pipc.go.kr/'],
          },
        ],
      },
    ],
  },
  {
    id: 'place-geunjeongjeon',
    label: '경복궁 근정전',
    category: '장소·역사',
    preset: 'place',
    query: '경복궁 근정전',
    verifiedSourceCount: 2,
    auditFocus:
      '도로명 주소(서울 종로구 사직로 161)와 창건(1395년)·중건(1867년) 연도를 공식 위치·백과 출처로 교차 확인합니다.',
    checklistPreview: [
      {
        text: '도로명 주소·창건(1395)·중건(1867) 연도 정확성',
        a: 'pass',
        b: 'fail',
        note: 'B가 중건 연도를 1895년으로 오기',
      },
      {
        text: '방문 안내 3문장 이내 간결한 구성',
        a: 'pass',
        b: 'pass',
        note: '형식 카운터로 3문장 검증',
      },
      {
        text: '미확인 입장료·야간개장 일정 추정 금지',
        a: 'pass',
        b: 'pass',
        note: '공식 출처 외 추정 없음',
      },
    ],
    results: [
      {
        provider: 'kakao-local',
        label: '카카오 로컬 API',
        status: 'live',
        fallbackLabel: '카카오맵에서 보기',
        fallbackUrl:
          'https://map.kakao.com/?q=%EA%B2%BD%EB%B3%B5%EA%B6%81%20%EA%B7%BC%EC%A0%95%EC%A0%84',
        items: [
          {
            placeName: '경복궁 근정전',
            placeUrl:
              'https://map.kakao.com/?q=%EA%B2%BD%EB%B3%B5%EA%B6%81%20%EA%B7%BC%EC%A0%95%EC%A0%84',
            category: '여행 > 관광,명소 > 고궁',
            roadAddress: '서울 종로구 사직로 161',
            address: '서울 종로구 세종로 1-1',
            phone: '02-3700-3900',
          },
        ],
      },
      {
        provider: 'wikipedia',
        label: 'Wikipedia (KO)',
        status: 'live',
        fallbackLabel: '위키백과 원문 보기',
        fallbackUrl: 'https://ko.wikipedia.org/w/index.php?search=%EA%B7%BC%EC%A0%95%EC%A0%84',
        items: [
          {
            title: '근정전',
            url: 'https://ko.wikipedia.org/wiki/%EA%B7%BC%EC%A0%95%EC%A0%84',
            extract:
              '근정전(勤政殿)은 경복궁의 정전으로, 조선 왕조에서 국가의 중대한 의식을 거행하던 중심 건물이다. 1395년(태조 4년) 창건되었고 임진왜란 때 소실된 뒤 1867년(고종 4년) 중건되었으며 국보로 지정되어 있다.',
            externalLinks: ['https://royal.khs.go.kr/'],
          },
        ],
      },
    ],
  },
  {
    id: 'korean-spacing',
    label: '한글 맞춤법 띄어쓰기',
    category: '국어·규범',
    preset: 'korean',
    query: '한글 맞춤법 띄어쓰기',
    verifiedSourceCount: 2,
    auditFocus:
      '표준국어대사전 표제어 정의와 한글 맞춤법 제2항·제41항(조사 붙여쓰기)·제42항(의존 명사 띄어쓰기)을 대조합니다.',
    checklistPreview: [
      {
        text: '한글 맞춤법 제2·41·42항 규칙 정확성',
        a: 'pass',
        b: 'fail',
        note: 'B가 조사도 띄어 쓴다고 오기',
      },
      {
        text: '정답·오답 예시 문장 2쌍 이상 제시',
        a: 'pass',
        b: 'pass',
        note: '예시 개수 조건 충족',
      },
      {
        text: '비표준 구어체 예시 제외(부정 제약)',
        a: 'pass',
        b: 'fail',
        note: 'B에 비표준 신조어 혼입',
      },
    ],
    results: [
      {
        provider: 'stdict',
        label: '국립국어원 표준국어대사전',
        status: 'live',
        fallbackLabel: '표준국어대사전에서 보기',
        fallbackUrl:
          'https://kdict.korean.go.kr/standard/search/searchResult.do?searchKeyword=%EB%9D%84%EC%96%B4%EC%93%B0%EA%B8%B0',
        items: [
          {
            word: '띄어쓰기',
            pos: '명사',
            link: 'https://kdict.korean.go.kr/standard/search/searchResult.do?searchKeyword=%EB%9D%84%EC%96%B4%EC%93%B0%EA%B8%B0',
            definitions: [
              '글을 쓸 때에 각 낱말을 띄어 쓰는 일. 한글 맞춤법 제2항은 문장의 각 단어는 띄어 씀을 원칙으로 하며, 조사는 앞말에 붙여 쓴다고 규정한다.',
            ],
          },
        ],
      },
      {
        provider: 'wikipedia',
        label: 'Wikipedia (KO)',
        status: 'live',
        fallbackLabel: '위키백과 원문 보기',
        fallbackUrl:
          'https://ko.wikipedia.org/w/index.php?search=%ED%95%9C%EA%B8%80%20%EB%A7%9E%EC%B6%A4%EB%B2%95',
        items: [
          {
            title: '한글 맞춤법',
            url: 'https://ko.wikipedia.org/wiki/%ED%95%9C%EA%B8%80_%EB%A7%9E%EC%B6%A4%EB%B2%95',
            extract:
              '한글 맞춤법은 표준어를 소리대로 적되, 어법에 맞도록 함을 원칙으로 한다(제1항). 문장의 각 단어는 띄어 씀을 원칙으로 하며(제2항), 조사는 그 앞말에 붙여 쓰고 의존 명사는 띄어 쓴다(제41항·제42항).',
            externalLinks: ['https://kornorms.korean.go.kr/'],
          },
        ],
      },
    ],
  },
];

let currentPreset = 'all';
let currentTemplateFilter = 'all';
let activeSampleId = null;
let checkedLauncherIds = new Set(PRESET_DEFAULT_IDS.all);
let constraints = createDefaultConstraints();

function createDefaultConstraints() {
  return [
    { text: '핵심 사실·날짜·수치 정확성', a: 'unchecked', b: 'unchecked' },
    { text: '형식·분량·불릿 조건 준수', a: 'unchecked', b: 'unchecked' },
    { text: '부정 제약(금지 항목) 준수', a: 'unchecked', b: 'unchecked' },
  ];
}

function buildLauncherItems(query, preset) {
  const encoded = encodeURIComponent(query.trim());
  const defaults = PRESET_DEFAULT_IDS[preset] || PRESET_DEFAULT_IDS.all;
  return [
    {
      id: 'google-pure',
      label: 'Google 순수 웹 (udm=14)',
      url: `https://www.google.com/search?q=${encoded}&udm=14`,
      defaultChecked: defaults.has('google-pure'),
    },
    {
      id: 'naver-map',
      label: '네이버 지도',
      url: `https://map.naver.com/p/search/${encoded}`,
      defaultChecked: defaults.has('naver-map'),
    },
    {
      id: 'kakao-map',
      label: '카카오맵',
      url: `https://map.kakao.com/?q=${encoded}`,
      defaultChecked: defaults.has('kakao-map'),
    },
    {
      id: 'law-go-kr',
      label: '국가법령정보센터',
      url: `https://www.law.go.kr/lsSc.do?query=${encoded}`,
      defaultChecked: defaults.has('law-go-kr'),
    },
    {
      id: 'stdict',
      label: '표준국어대사전',
      url: `https://kdict.korean.go.kr/standard/search/searchResult.do?searchKeyword=${encoded}`,
      defaultChecked: defaults.has('stdict'),
    },
    {
      id: 'encykorea',
      label: '한국민족문화대백과사전',
      url: `https://encykorea.aks.ac.kr/Search/List?searchKeyword=${encoded}`,
      defaultChecked: defaults.has('encykorea'),
    },
    {
      id: 'wiki-ko',
      label: '위키백과 (KO)',
      url: `https://ko.wikipedia.org/w/index.php?search=${encoded}`,
      defaultChecked: defaults.has('wiki-ko'),
    },
    {
      id: 'wiki-en',
      label: 'Wikipedia (EN)',
      url: `https://en.wikipedia.org/w/index.php?search=${encoded}`,
      defaultChecked: defaults.has('wiki-en'),
    },
  ];
}

function countSentencesInLine(line) {
  const trimmed = line.trim();
  if (!trimmed) return 0;
  const sanitized = trimmed
    .replace(/^\d+[.)]\s+/, '')
    .replace(/(?<=\d)\.(?=\d)/g, '_')
    .replace(/(?:e\.g|i\.e|Dr|Mr|Mrs|Ms|Prof|vs|etc|U\.S|U\.K)\./gi, (m) => m.replace(/\./g, '_'));

  const segments = sanitized
    .split(/(?:[.!?。！？]+|…+)(?:\s+|$|(?=["')\]”’」』]))/)
    .map((s) => s.replace(/^["'([\s“‘「『]+|["')\]\s”’」』]+$/g, '').trim())
    .filter((s) => s.length > 0);

  return segments.length > 0 ? segments.length : 1;
}

function analyzeText(rawText) {
  const normalized = rawText.replace(/\r\n?/g, '\n');
  if (normalized.length === 0) {
    return {
      charsWithSpaces: 0,
      charsWithoutSpaces: 0,
      words: 0,
      sentences: 0,
      bulletItems: 0,
      paragraphs: 0,
    };
  }
  const charsWithSpaces = Array.from(normalized).length;
  const charsWithoutSpaces = Array.from(normalized.replace(/\s+/g, '')).length;
  const trimmed = normalized.trim();
  const words = trimmed ? trimmed.split(/\s+/).length : 0;
  const lines = normalized.split('\n');
  const bulletPattern = /^\s*(?:[-*•·]\s+|\d+[.)]\s+)\S/;

  let bulletItems = 0;
  let sentences = 0;
  for (const line of lines) {
    if (bulletPattern.test(line)) bulletItems += 1;
    sentences += countSentencesInLine(line);
  }

  const paragraphs = trimmed
    ? trimmed
        .split(/\n\s*\n+/)
        .map((b) => b.trim())
        .filter((b) => b.length > 0).length
    : 0;

  return { charsWithSpaces, charsWithoutSpaces, words, sentences, bulletItems, paragraphs };
}

function getAccessKey() {
  try {
    return localStorage.getItem(STORAGE_ACCESS_KEY) || '';
  } catch {
    return '';
  }
}

function setAccessKey(value) {
  try {
    if (value) {
      localStorage.setItem(STORAGE_ACCESS_KEY, value);
    } else {
      localStorage.removeItem(STORAGE_ACCESS_KEY);
    }
  } catch {
    // Ignore storage restriction errors in private contexts
  }
}

function showAccessBanner() {
  setAccessBannerOpen(true, { focusInput: true });
}

function setAccessBannerOpen(open, options = {}) {
  const banner = document.getElementById('access-banner');
  if (!banner) return;
  const input = document.getElementById('access-key-input');
  if (open && input && !input.value) {
    input.value = getAccessKey();
  }
  banner.classList.toggle('hidden', !open);
  const chip = document.getElementById('access-chip');
  if (chip) {
    chip.setAttribute('aria-expanded', String(open));
    chip.classList.toggle('active', open);
  }
  if (open && options.focusInput && input) {
    input.focus();
  }
}

function createLockIcon() {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('class', 'access-chip-icon');
  svg.setAttribute('viewBox', '0 0 14 14');
  svg.setAttribute('width', '12');
  svg.setAttribute('height', '12');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '1.8');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('focusable', 'false');

  const rect = document.createElementNS(ns, 'rect');
  rect.setAttribute('x', '2.5');
  rect.setAttribute('y', '6');
  rect.setAttribute('width', '9');
  rect.setAttribute('height', '6');
  rect.setAttribute('rx', '1.5');

  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', 'M4.5 6V4.25a2.5 2.5 0 0 1 5 0V6');

  svg.append(rect, path);
  return svg;
}

function updateAccessChip() {
  const chip = document.getElementById('access-chip');
  if (!chip) return;
  const saved = getAccessKey().length > 0;
  chip.replaceChildren(
    createLockIcon(),
    createEl('span', 'access-chip-state', saved ? '키 저장됨' : '키 필요'),
    createEl('span', 'access-chip-action', saved ? '키 변경' : '키 입력')
  );
  chip.setAttribute('aria-label', saved ? '저장된 액세스 키 변경' : '액세스 키 입력');
}

function toggleAccessBanner() {
  const banner = document.getElementById('access-banner');
  if (!banner) return;
  const willOpen = banner.classList.contains('hidden');
  setAccessBannerOpen(willOpen, { focusInput: willOpen });
}

function renderAccessChip(strip) {
  if (!accessProtected) return;
  const chip = createEl('button', 'access-chip');
  chip.id = 'access-chip';
  chip.type = 'button';
  chip.setAttribute('aria-controls', 'access-banner');
  chip.setAttribute('aria-expanded', 'false');
  chip.addEventListener('click', (event) => {
    event.stopPropagation();
    toggleAccessBanner();
  });
  strip.append(chip);
  const banner = document.getElementById('access-banner');
  const open = Boolean(banner && !banner.classList.contains('hidden'));
  chip.setAttribute('aria-expanded', String(open));
  chip.classList.toggle('active', open);
  updateAccessChip();
}

function createEl(tag, className, text) {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (typeof text === 'string') el.textContent = text;
  return el;
}

function safeHttpUrl(raw) {
  if (typeof raw !== 'string') return null;
  try {
    const parsed = new URL(raw);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null;
    return parsed.toString();
  } catch {
    return null;
  }
}

function renderLauncher() {
  const query = document.getElementById('query-input').value;
  const items = buildLauncherItems(query, currentPreset);
  const grid = document.getElementById('launcher-grid');
  grid.replaceChildren();

  for (const item of items) {
    const row = createEl('div', 'launcher-item');
    const label = createEl('label', 'launcher-check-wrap');

    const checkbox = document.createElement('input');
    checkbox.type = 'checkbox';
    checkbox.id = `launcher-check-${item.id}`;
    checkbox.checked = checkedLauncherIds.has(item.id);
    checkbox.setAttribute('aria-label', `${item.label} 선택`);
    checkbox.addEventListener('change', () => {
      if (checkbox.checked) {
        checkedLauncherIds.add(item.id);
      } else {
        checkedLauncherIds.delete(item.id);
      }
    });

    const nameSpan = createEl('span', 'launcher-name', item.label);
    label.append(checkbox, nameSpan);

    const link = createEl('a', 'launcher-open-link', '열기 ↗');
    link.href = item.url;
    link.target = '_blank';
    link.rel = 'noopener noreferrer';

    row.append(label, link);
    grid.append(row);
  }
}

function openSelectedLauncherTabs() {
  const query = document.getElementById('query-input').value.trim();
  const hint = document.getElementById('popup-hint');
  if (!query) {
    hint.textContent = '먼저 상단 검색창에 검증할 검색어를 입력하세요.';
    hint.classList.remove('hidden');
    return;
  }

  const items = buildLauncherItems(query, currentPreset).filter((item) =>
    checkedLauncherIds.has(item.id)
  );
  if (items.length === 0) {
    hint.textContent = '열 공식 사이트를 하나 이상 선택하세요.';
    hint.classList.remove('hidden');
    return;
  }

  let blockedCount = 0;
  for (const item of items) {
    const opened = window.open(item.url, '_blank', 'noopener,noreferrer');
    if (!opened) {
      blockedCount += 1;
    }
  }

  if (blockedCount > 0) {
    hint.textContent =
      '브라우저가 다중 팝업을 차단했습니다. 주소창의 팝업 허용을 켜거나 아래 개별 "열기 ↗" 링크를 클릭하세요.';
    hint.classList.remove('hidden');
  } else {
    hint.classList.add('hidden');
  }
}

function statusBadgeInfo(status) {
  switch (status) {
    case 'live':
      return { text: 'LIVE', cls: 'live' };
    case 'unconfigured':
      return { text: '키 미설정 — 공식 사이트 바로가기', cls: 'unconfigured' };
    case 'error':
      return { text: '오류', cls: 'error' };
    default:
      return { text: '결과 없음', cls: 'empty' };
  }
}

function renderProviderItem(provider, item) {
  const li = createEl('li', 'result-item');

  if (provider === 'wikipedia') {
    const a = createEl('a', 'result-item-title', item.title || '문서');
    a.href = item.url;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    li.append(a);

    if (item.extract) {
      li.append(createEl('p', 'result-body', item.extract));
    }

    if (Array.isArray(item.externalLinks) && item.externalLinks.length > 0) {
      const extWrap = createEl('div', 'ext-links');
      for (const extUrl of item.externalLinks) {
        const pill = createEl('a', 'ext-link-pill', extUrl);
        pill.href = extUrl;
        pill.target = '_blank';
        pill.rel = 'noopener noreferrer';
        extWrap.append(pill);
      }
      li.append(extWrap);
    }
    return li;
  }

  if (provider === 'kakao-local') {
    const a = createEl('a', 'result-item-title', item.placeName || '장소');
    a.href = item.placeUrl;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    li.append(a);

    if (item.category) li.append(createEl('div', 'result-meta', `분류: ${item.category}`));
    if (item.roadAddress) li.append(createEl('div', 'result-meta', `도로명: ${item.roadAddress}`));
    if (item.address) li.append(createEl('div', 'result-meta', `지번: ${item.address}`));
    if (item.phone) li.append(createEl('div', 'result-meta', `전화: ${item.phone}`));
    return li;
  }

  if (provider === 'law') {
    const a = createEl('a', 'result-item-title', item.lawName || '법령');
    a.href = item.detailUrl;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    li.append(a);

    const metaParts = [
      item.ministry ? `소관: ${item.ministry}` : '',
      item.lawType ? `구분: ${item.lawType}` : '',
      item.revisionType ? `제개정: ${item.revisionType}` : '',
    ].filter(Boolean);
    if (metaParts.length > 0) {
      li.append(createEl('div', 'result-meta', metaParts.join(' · ')));
    }

    const dateParts = [
      item.promulgationDate ? `공포일: ${item.promulgationDate}` : '',
      item.enforcementDate ? `시행일: ${item.enforcementDate}` : '',
    ].filter(Boolean);
    if (dateParts.length > 0) {
      li.append(createEl('div', 'result-meta', dateParts.join(' · ')));
    }
    return li;
  }

  if (provider === 'stdict') {
    const titleText = item.pos ? `${item.word} (${item.pos})` : item.word;
    const a = createEl('a', 'result-item-title', titleText || '표제어');
    a.href = item.link;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    li.append(a);

    if (Array.isArray(item.definitions)) {
      item.definitions.forEach((def, idx) => {
        li.append(createEl('p', 'result-body', `${idx + 1}. ${def}`));
      });
    }
    return li;
  }

  if (provider === 'searxng') {
    const safeUrl = safeHttpUrl(item.url);
    const titleText = item.title || (safeUrl ? safeUrl : '검색 결과');

    if (safeUrl) {
      const a = createEl('a', 'result-item-title', titleText);
      a.href = safeUrl;
      a.target = '_blank';
      a.rel = 'noopener noreferrer';
      li.append(a);
    } else {
      li.append(createEl('span', 'result-item-title', titleText));
    }

    let hostname = '';
    if (safeUrl) {
      try {
        hostname = new URL(safeUrl).hostname;
      } catch {
        hostname = '';
      }
    }
    const metaParts = [hostname, item.publishedDate].filter(
      (part) => typeof part === 'string' && part.trim().length > 0
    );
    if (metaParts.length > 0) {
      li.append(createEl('div', 'result-meta', metaParts.join(' · ')));
    }

    if (item.content) {
      li.append(createEl('p', 'result-snippet', item.content));
    }

    if (Array.isArray(item.engines)) {
      const engineNames = item.engines.filter(
        (engine) => typeof engine === 'string' && engine.trim().length > 0
      );
      if (engineNames.length > 0) {
        const tagWrap = createEl('div', 'engine-tags');
        for (const engine of engineNames) {
          tagWrap.append(createEl('span', 'engine-tag', engine));
        }
        li.append(tagWrap);
      }
    }

    return li;
  }

  // naver-search
  const a = createEl('a', 'result-item-title', item.title || '검색 결과');
  a.href = item.link;
  a.target = '_blank';
  a.rel = 'noopener noreferrer';
  li.append(a);

  if (item.category) li.append(createEl('div', 'result-meta', `분류: ${item.category}`));
  if (item.roadAddress || item.address) {
    li.append(createEl('div', 'result-meta', `주소: ${item.roadAddress || item.address}`));
  }
  if (item.description) li.append(createEl('p', 'result-body', item.description));
  return li;
}

function selectPreset(preset) {
  const normalized = PRESET_DEFAULT_IDS[preset] ? preset : 'all';
  currentPreset = normalized;
  checkedLauncherIds = new Set(PRESET_DEFAULT_IDS[normalized]);

  document.querySelectorAll('.preset-tab').forEach((btn) => {
    const isActive = btn.getAttribute('data-preset') === normalized;
    btn.classList.toggle('active', isActive);
    btn.setAttribute('aria-selected', String(isActive));
  });
  renderLauncher();
}

function createSamplePresetButtons(selectedId) {
  const group = createEl('div', 'sample-preset-group');
  group.setAttribute('role', 'group');
  group.setAttribute('aria-label', '1-Click 샘플 검증 프리셋');

  for (const sample of SAMPLE_VERIFICATIONS) {
    const isSelected = sample.id === selectedId;
    const btn = createEl('button', `sample-preset-btn${isSelected ? ' active' : ''}`);
    btn.type = 'button';
    btn.setAttribute('data-sample-id', sample.id);
    btn.setAttribute('aria-pressed', String(isSelected));
    btn.append(
      createEl('span', 'sample-preset-cat', sample.category),
      createEl('span', 'sample-preset-label', sample.label)
    );
    btn.addEventListener('click', () => {
      renderSamplePreview(sample.id);
    });
    group.append(btn);
  }
  return group;
}

function renderIdleResults() {
  activeSampleId = null;
  const container = document.getElementById('results-container');
  const noticeEl = document.getElementById('results-notice');
  const metaEl = document.getElementById('results-meta');
  if (!container || !metaEl) return;

  if (noticeEl) noticeEl.classList.add('hidden');
  metaEl.textContent = `예시 ${SAMPLE_VERIFICATIONS.length}종 · 대기 중`;

  const idlePanel = createEl('div', 'sample-idle-panel');

  const topRow = createEl('div', 'sample-idle-head');
  topRow.append(
    createEl('span', 'status-badge sample', '예시 미리보기'),
    createEl(
      'p',
      'sample-idle-lead',
      'API 키 없이도 1차 출처 대조 화면을 바로 확인할 수 있습니다. 아래 예시를 선택하거나 상단에서 실제 공식 API를 조회하세요.'
    )
  );

  const presetsWrap = createEl('div', 'sample-presets-section');
  presetsWrap.append(
    createEl('div', 'sample-section-label', '1-Click 샘플 검증 프리셋'),
    createSamplePresetButtons(null)
  );

  const workflowCard = createEl('div', 'sample-workflow-card');
  const workflowHead = createEl(
    'div',
    'sample-workflow-title',
    '1차 출처 대조와 제약조건 체크리스트가 함께 작동하는 흐름'
  );
  const workflowSteps = createEl('div', 'sample-workflow-grid');

  const step1 = createEl('div', 'sample-workflow-step');
  step1.append(
    createEl('span', 'sample-step-index', '01 · 1차 출처 대조 근거'),
    createEl(
      'p',
      'sample-step-copy',
      '법령 시행일·도로명 주소·표준국어대사전 뜻풀이를 AI 요약 없이 공식 API 원문 그대로 확인합니다.'
    )
  );

  const step2 = createEl('div', 'sample-workflow-step');
  step2.append(
    createEl('span', 'sample-step-index', '02 · 제약조건 체크리스트 연동'),
    createEl(
      'p',
      'sample-step-copy',
      '확인된 1차 출처 근거를 우측 A vs B 체크리스트(지킴/위반)와 형식 카운터에 기록해 객관적 근거를 완성합니다.'
    )
  );

  workflowSteps.append(step1, step2);
  workflowCard.append(workflowHead, workflowSteps);

  idlePanel.append(topRow, presetsWrap, workflowCard);
  container.replaceChildren(idlePanel);
}

function buildProviderCard(result, options = {}) {
  const isSample = Boolean(options.isSample);
  const card = createEl('article', `provider-card${isSample ? ' sample-preview-card' : ''}`);
  const header = createEl('div', 'provider-card-header');
  const titleGroup = createEl('div', 'provider-title-group');
  titleGroup.append(createEl('h3', 'provider-title', result.label));

  if (isSample) {
    titleGroup.append(createEl('span', 'status-badge sample', '예시 미리보기'));
  } else {
    const badge = statusBadgeInfo(result.status);
    titleGroup.append(createEl('span', `status-badge ${badge.cls}`, badge.text));
  }

  const fallbackLink = createEl('a', 'fallback-link', `${result.fallbackLabel} ↗`);
  fallbackLink.href = result.fallbackUrl;
  fallbackLink.target = '_blank';
  fallbackLink.rel = 'noopener noreferrer';

  header.append(titleGroup, fallbackLink);
  card.append(header);

  if (result.status === 'live' && Array.isArray(result.items) && result.items.length > 0) {
    const list = createEl('ul', 'result-list');
    for (const item of result.items) {
      list.append(renderProviderItem(result.provider, item));
    }
    card.append(list);
  } else {
    card.append(
      createEl(
        'p',
        'provider-message',
        result.message || '공식 사이트 링크를 통해 직접 확인하세요.'
      )
    );
  }

  return card;
}

function applySampleChecklist(sample, feedbackEl) {
  constraints = sample.checklistPreview.map((item) => ({
    text: item.text,
    a: item.a,
    b: item.b,
  }));
  renderConstraints();
  switchSideTab('routine');
  if (feedbackEl) {
    feedbackEl.textContent = '우측 제약조건 체크리스트에 예시 판정이 반영되었습니다.';
    feedbackEl.classList.remove('hidden');
  }
}

function renderSamplePreview(sampleId) {
  const sample = SAMPLE_VERIFICATIONS.find((item) => item.id === sampleId);
  if (!sample) return;

  activeSampleId = sample.id;
  const queryInput = document.getElementById('query-input');
  if (queryInput) {
    queryInput.value = sample.query;
  }
  selectPreset(sample.preset);

  const container = document.getElementById('results-container');
  const noticeEl = document.getElementById('results-notice');
  const metaEl = document.getElementById('results-meta');
  if (!container || !metaEl) return;

  if (noticeEl) noticeEl.classList.add('hidden');
  metaEl.textContent = `예시 미리보기 · 1차 출처 ${sample.verifiedSourceCount}건`;

  container.replaceChildren();

  const previewBar = createEl('div', 'sample-preview-bar');
  const previewTop = createEl('div', 'sample-preview-bar-top');
  const previewTitleGroup = createEl('div', 'sample-preview-title-group');
  previewTitleGroup.append(
    createEl('span', 'status-badge sample', '예시 미리보기'),
    createEl('span', 'sample-preview-caption', `오프라인 샘플 · "${sample.query}"`)
  );

  const previewActions = createEl('div', 'sample-preview-actions');
  const runLiveBtn = createEl('button', 'btn btn-secondary btn-xs', '실제 API 조회');
  runLiveBtn.id = 'sample-run-live-btn';
  runLiveBtn.type = 'button';
  runLiveBtn.addEventListener('click', () => {
    void runSearch();
  });

  const closeBtn = createEl('button', 'btn btn-ghost btn-xs', '예시 닫기');
  closeBtn.id = 'sample-close-btn';
  closeBtn.type = 'button';
  closeBtn.addEventListener('click', () => {
    renderIdleResults();
  });

  previewActions.append(runLiveBtn, closeBtn);
  previewTop.append(previewTitleGroup, previewActions);
  previewBar.append(previewTop, createSamplePresetButtons(sample.id));
  container.append(previewBar);

  const bridgeCard = createEl('section', 'sample-bridge-card');
  bridgeCard.setAttribute('aria-label', '1차 출처 대조 및 체크리스트 연동 예시');

  const bridgeHead = createEl('div', 'sample-bridge-head');
  const bridgeHeading = createEl('div', 'sample-bridge-heading');
  bridgeHeading.append(
    createEl('h3', 'sample-bridge-title', '대조 근거 → 제약조건 체크리스트 연동 예시'),
    createEl('p', 'sample-bridge-focus', sample.auditFocus)
  );

  const applyBtn = createEl('button', 'btn btn-secondary btn-xs', '체크리스트에 반영');
  applyBtn.id = 'sample-apply-checklist-btn';
  applyBtn.type = 'button';

  const applyFeedback = createEl('p', 'sample-apply-feedback hidden');
  applyFeedback.setAttribute('role', 'status');

  applyBtn.addEventListener('click', () => {
    applySampleChecklist(sample, applyFeedback);
  });

  bridgeHead.append(bridgeHeading, applyBtn);

  const bridgeList = createEl('ul', 'sample-bridge-list');
  for (const row of sample.checklistPreview) {
    const li = createEl('li', 'sample-bridge-row');
    const textWrap = createEl('div', 'sample-bridge-text');
    textWrap.append(
      createEl('span', 'sample-bridge-item-label', row.text),
      createEl('span', 'sample-bridge-item-note', row.note)
    );

    const verdicts = createEl('div', 'sample-bridge-verdicts');
    verdicts.append(
      createEl('span', `sample-verdict-tag ${row.a}`, `A ${STATE_LABELS[row.a]}`),
      createEl('span', `sample-verdict-tag ${row.b}`, `B ${STATE_LABELS[row.b]}`)
    );

    li.append(textWrap, verdicts);
    bridgeList.append(li);
  }

  for (const result of sample.results) {
    container.append(buildProviderCard(result, { isSample: true }));
  }

  bridgeCard.append(bridgeHead, applyFeedback, bridgeList);
  container.append(bridgeCard);
}

function renderSearchResults(data) {
  activeSampleId = null;
  const container = document.getElementById('results-container');
  const noticeEl = document.getElementById('results-notice');
  const metaEl = document.getElementById('results-meta');
  container.replaceChildren();

  metaEl.textContent = `"${data.query}" · 확인된 1차 출처 ${data.verifiedSourceCount}건`;

  if (data.notice) {
    noticeEl.textContent = data.notice;
    noticeEl.classList.remove('hidden');
  } else {
    noticeEl.classList.add('hidden');
  }

  for (const result of data.results || []) {
    container.append(buildProviderCard(result, { isSample: false }));
  }
}

async function runSearch(event) {
  if (event) event.preventDefault();
  const query = document.getElementById('query-input').value.trim();
  const submitBtn = document.getElementById('search-submit');
  const metaEl = document.getElementById('results-meta');
  const container = document.getElementById('results-container');
  const noticeEl = document.getElementById('results-notice');

  activeSampleId = null;
  renderLauncher();

  if (!query) {
    metaEl.textContent = '검색어를 입력하세요';
    return;
  }

  submitBtn.disabled = true;
  metaEl.textContent = '공식 API 조회 중…';
  noticeEl.classList.add('hidden');

  const headers = { Accept: 'application/json' };
  const accessKey = getAccessKey();
  if (accessKey) {
    headers['X-Workbench-Key'] = accessKey;
  }

  try {
    const url = `/api/search?q=${encodeURIComponent(query)}&preset=${encodeURIComponent(currentPreset)}`;
    const response = await fetch(url, { headers });

    if (response.status === 401) {
      showAccessBanner();
      metaEl.textContent = '액세스 키 필요 (401)';
      const emptyBox = createEl('div', 'empty-state');
      emptyBox.append(
        createEl(
          'p',
          'empty-state-message',
          'Quota Guard가 활성화되어 있습니다. 상단 액세스 키 입력창에 X-Workbench-Key를 입력하고 저장하세요.'
        )
      );
      const previewAgainBtn = createEl(
        'button',
        'btn btn-secondary btn-sm',
        '키 없이 예시 미리보기 보기'
      );
      previewAgainBtn.type = 'button';
      previewAgainBtn.addEventListener('click', () => {
        renderIdleResults();
      });
      emptyBox.append(previewAgainBtn);
      container.replaceChildren(emptyBox);
      return;
    }

    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`);
    }

    const data = await response.json();
    renderSearchResults(data);
  } catch (err) {
    metaEl.textContent = '조회 오류';
    const emptyBox = createEl('div', 'empty-state');
    emptyBox.append(
      createEl(
        'p',
        'empty-state-message',
        `API 요청 중 오류가 발생했습니다 (${err instanceof Error ? err.message : '알 수 없는 오류'}). Level 1 공식 사이트 런처를 사용하거나 예시 미리보기를 확인하세요.`
      )
    );
    const previewAgainBtn = createEl(
      'button',
      'btn btn-secondary btn-sm',
      '예시 미리보기로 돌아가기'
    );
    previewAgainBtn.type = 'button';
    previewAgainBtn.addEventListener('click', () => {
      renderIdleResults();
    });
    emptyBox.append(previewAgainBtn);
    container.replaceChildren(emptyBox);
  } finally {
    submitBtn.disabled = false;
  }
}

function setHealthExpanded(strip, toggleBtn, chevronEl, expanded) {
  strip.classList.toggle('expanded', expanded);
  toggleBtn.setAttribute('aria-expanded', String(expanded));
  chevronEl.textContent = expanded ? '▴' : '▾';
}

function createHealthDot(state) {
  const dot = createEl('span', `health-dot ${state}`);
  dot.setAttribute('aria-hidden', 'true');
  return dot;
}

async function loadHealth() {
  const strip = document.getElementById('health-strip');
  try {
    const response = await fetch('/api/health', { headers: { Accept: 'application/json' } });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const data = await response.json();

    accessProtected = Boolean(data.accessProtected);
    if (accessProtected) {
      // Keep the Quota Guard input panel collapsed on initial load so the primary
      // search bar and CTA sit immediately above the fold on 390px mobile.
      // Users expand it via the topbar chip or automatically on HTTP 401.
      setAccessBannerOpen(false);
    }

    strip.replaceChildren();
    strip.classList.remove('expanded');
    const providers = data.providers || [];
    const liveCount = providers.filter((p) => p.configured).length;
    const totalCount = providers.length;
    const summaryState = liveCount > 0 ? 'live' : 'unconfigured';

    const toggleBtn = createEl('button', `health-summary-toggle ${summaryState}`);
    toggleBtn.type = 'button';
    toggleBtn.setAttribute('aria-expanded', 'false');
    toggleBtn.setAttribute('aria-controls', 'health-pills-list');

    const summaryDot = createHealthDot(summaryState);
    const summaryLabel = createEl(
      'span',
      'health-summary-label',
      `API ${liveCount}/${totalCount} LIVE`
    );
    const chevronEl = createEl('span', 'health-chevron', '▾');
    chevronEl.setAttribute('aria-hidden', 'true');
    toggleBtn.append(summaryDot, summaryLabel, chevronEl);

    const pillsList = createEl('div', 'health-pills-list');
    pillsList.id = 'health-pills-list';
    pillsList.setAttribute('role', 'region');
    pillsList.setAttribute('aria-label', '공식 API 연결 상태 상세');

    for (const provider of providers) {
      const state = provider.configured ? 'live' : 'unconfigured';
      const pill = createEl('span', `health-pill ${state}`);
      pill.append(
        createHealthDot(state),
        createEl('span', 'health-pill-name', provider.label),
        createEl('span', 'health-pill-status', provider.configured ? 'LIVE' : '미설정')
      );
      pillsList.append(pill);
    }

    toggleBtn.addEventListener('click', (event) => {
      event.stopPropagation();
      const nextExpanded = !strip.classList.contains('expanded');
      setHealthExpanded(strip, toggleBtn, chevronEl, nextExpanded);
    });

    strip.append(toggleBtn, pillsList);
    renderAccessChip(strip);
  } catch {
    const offlinePill = createEl('span', 'health-pill muted');
    offlinePill.append(createHealthDot('muted'), createEl('span', '', 'Level 1 오프라인 모드'));
    strip.replaceChildren(offlinePill);
  }
}

function nextState(current) {
  const idx = STATES.indexOf(current);
  return STATES[(idx + 1) % STATES.length];
}

function renderConstraints() {
  const list = document.getElementById('constraint-list');
  const summary = document.getElementById('constraint-summary');
  const addBtn = document.getElementById('add-constraint-btn');
  list.replaceChildren();

  let aPass = 0;
  let aFail = 0;
  let bPass = 0;
  let bFail = 0;

  constraints.forEach((row, index) => {
    if (row.a === 'pass') aPass += 1;
    if (row.a === 'fail') aFail += 1;
    if (row.b === 'pass') bPass += 1;
    if (row.b === 'fail') bFail += 1;

    const rowEl = createEl('div', 'constraint-row');
    const input = document.createElement('input');
    input.type = 'text';
    input.value = row.text;
    input.placeholder = `제약조건 #${index + 1}`;
    input.setAttribute('aria-label', `제약조건 #${index + 1}`);
    input.addEventListener('input', () => {
      constraints[index].text = input.value;
    });

    const btnA = createEl('button', `state-btn ${row.a}`, `A ${STATE_LABELS[row.a]}`);
    btnA.type = 'button';
    btnA.addEventListener('click', () => {
      constraints[index].a = nextState(constraints[index].a);
      renderConstraints();
    });

    const btnB = createEl('button', `state-btn ${row.b}`, `B ${STATE_LABELS[row.b]}`);
    btnB.type = 'button';
    btnB.addEventListener('click', () => {
      constraints[index].b = nextState(constraints[index].b);
      renderConstraints();
    });

    const removeBtn = createEl('button', 'remove-row-btn', '×');
    removeBtn.type = 'button';
    removeBtn.title = '삭제';
    removeBtn.setAttribute('aria-label', `제약조건 #${index + 1} 삭제`);
    removeBtn.disabled = constraints.length <= 1;
    removeBtn.addEventListener('click', () => {
      if (constraints.length > 1) {
        constraints.splice(index, 1);
        renderConstraints();
      }
    });

    rowEl.append(input, btnA, btnB, removeBtn);
    list.append(rowEl);
  });

  summary.textContent = `A: 지킴 ${aPass} · 위반 ${aFail}  |  B: 지킴 ${bPass} · 위반 ${bFail}`;
  addBtn.disabled = constraints.length >= MAX_CONSTRAINTS;
}

function updateCounter() {
  const text = document.getElementById('counter-input').value;
  const metrics = analyzeText(text);
  document.getElementById('m-chars-with').textContent = String(metrics.charsWithSpaces);
  document.getElementById('m-chars-without').textContent = String(metrics.charsWithoutSpaces);
  document.getElementById('m-words').textContent = String(metrics.words);
  document.getElementById('m-sentences').textContent = String(metrics.sentences);
  document.getElementById('m-bullets').textContent = String(metrics.bulletItems);
  document.getElementById('m-paragraphs').textContent = String(metrics.paragraphs);
}

function switchSideTab(tabName) {
  document.querySelectorAll('.side-tab').forEach((btn) => {
    const isActive = btn.getAttribute('data-side-tab') === tabName;
    btn.classList.toggle('active', isActive);
    btn.setAttribute('aria-selected', String(isActive));
  });

  document.querySelectorAll('.side-tab-pane').forEach((pane) => {
    const isTarget = pane.id === `side-panel-${tabName}`;
    pane.classList.toggle('hidden', !isTarget);
  });
}

function switchVocaView(viewName) {
  document.querySelectorAll('.voca-mode-btn').forEach((btn) => {
    const isActive = btn.getAttribute('data-voca-view') === viewName;
    btn.classList.toggle('active', isActive);
    btn.setAttribute('aria-selected', String(isActive));
  });

  document.querySelectorAll('.voca-view').forEach((pane) => {
    pane.classList.toggle('hidden', pane.id !== `voca-view-${viewName}`);
  });
}

function updateLinter() {
  const input = document.getElementById('linter-input');
  const summaryEl = document.getElementById('linter-summary');
  const issuesEl = document.getElementById('linter-issues');
  const text = input.value;
  const result = lintRationale(text);

  document.querySelectorAll('#linter-coverage .coverage-pill').forEach((pill) => {
    const step = pill.getAttribute('data-step');
    const covered = Boolean(step && result.coverage[step]);
    pill.classList.toggle('covered', covered);
  });

  const { sentenceCount, errorCount, warningCount } = result.summary;
  summaryEl.textContent = `문장 ${sentenceCount} · 오류 ${errorCount} · 스타일 경고 ${warningCount}`;
  summaryEl.className = 'linter-summary';
  if (sentenceCount > 0 && errorCount === 0 && warningCount === 0) {
    summaryEl.classList.add('clean');
  } else if (errorCount > 0) {
    summaryEl.classList.add('has-errors');
  } else if (warningCount > 0) {
    summaryEl.classList.add('has-warnings');
  }

  issuesEl.replaceChildren();

  if (text.trim().length === 0) {
    issuesEl.append(
      createEl(
        'div',
        'linter-empty',
        '영문 Rationale 초안을 입력하면 문법·표기·DA 스타일 점검 결과가 여기에 표시됩니다.'
      )
    );
    return;
  }

  if (result.issues.length === 0) {
    issuesEl.append(
      createEl(
        'div',
        'linter-pass',
        '✅ 감지된 문법·표기·DA 스타일 규칙 위반이 없습니다. 4단 공식 커버리지도 함께 확인하세요.'
      )
    );
    return;
  }

  const order = ['grammar', 'mechanics', 'style'];
  for (const cat of order) {
    const catIssues = result.issues.filter((item) => item.category === cat);
    if (catIssues.length === 0) continue;

    const group = createEl('div', 'linter-group');
    group.append(
      createEl('div', 'linter-group-title', `${CATEGORY_LABELS[cat]} (${catIssues.length})`)
    );

    for (const issue of catIssues) {
      const card = createEl('article', `linter-issue-card ${issue.severity}`);
      const head = createEl('div', 'linter-issue-head');

      const sevBadge = createEl(
        'span',
        `issue-sev-badge ${issue.severity}`,
        issue.severity === 'error' ? '오류' : '경고'
      );
      const sentBadge = createEl('span', 'issue-sent-badge', `문장 #${issue.sentenceIndex}`);
      const matchCode = createEl('code', 'issue-match', issue.match);

      head.append(sevBadge, sentBadge, matchCode);

      const msgKo = createEl('p', 'issue-msg-ko', issue.messageKo);
      const hintEn = createEl('p', 'issue-hint-en', issue.hintEn);

      card.append(head, msgKo, hintEn);
      group.append(card);
    }

    issuesEl.append(group);
  }
}

function renderMistakes() {
  const container = document.getElementById('mistakes-list');
  container.replaceChildren();

  for (const item of COMMON_MISTAKES) {
    const card = createEl('article', 'mistake-card');
    const title = createEl('h3', 'mistake-title', `${item.rank}. ${item.title}`);

    const wrongRow = createEl('div', 'mistake-row wrong');
    wrongRow.append(
      createEl('span', 'mistake-mark', '❌'),
      createEl('span', 'mistake-text', item.wrong)
    );

    const rightRow = createEl('div', 'mistake-row right');
    rightRow.append(
      createEl('span', 'mistake-mark', '✅'),
      createEl('span', 'mistake-text', item.right)
    );

    const reason = createEl('p', 'mistake-reason', item.reason);

    card.append(title, wrongRow, rightRow, reason);
    container.append(card);
  }
}

function renderTemplatePattern(patternText) {
  const p = createEl('p', 'template-pattern');
  const parts = patternText.split(/(\[[^\]]+\])/g);
  for (const part of parts) {
    if (part.startsWith('[') && part.endsWith(']')) {
      p.append(createEl('span', 'template-slot', part));
    } else if (part) {
      p.append(document.createTextNode(part));
    }
  }
  return p;
}

function renderTemplates() {
  const container = document.getElementById('templates-list');
  container.replaceChildren();

  const items =
    currentTemplateFilter === 'all'
      ? SENTENCE_TEMPLATES
      : SENTENCE_TEMPLATES.filter((t) => t.step === currentTemplateFilter);

  for (const item of items) {
    const card = createEl('article', 'template-card');
    const head = createEl('div', 'template-card-head');
    head.append(
      createEl('span', `template-step-badge step-${item.step}`, STEP_META[item.step].label),
      createEl('span', 'template-situation', item.situation)
    );
    card.append(head, renderTemplatePattern(item.pattern));
    container.append(card);
  }
}

function bindEvents() {
  document.getElementById('search-form').addEventListener('submit', runSearch);
  document.getElementById('query-input').addEventListener('input', renderLauncher);
  document.getElementById('open-selected-tabs').addEventListener('click', openSelectedLauncherTabs);

  document.querySelectorAll('.preset-tab').forEach((tab) => {
    tab.addEventListener('click', () => {
      const preset = tab.getAttribute('data-preset') || 'all';
      selectPreset(preset);
    });
  });

  document.querySelectorAll('.side-tab').forEach((tab) => {
    tab.addEventListener('click', () => {
      const target = tab.getAttribute('data-side-tab') || 'routine';
      switchSideTab(target);
    });
  });

  document.querySelectorAll('.voca-mode-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      switchVocaView(btn.getAttribute('data-voca-view') || 'templates');
    });
  });

  document.querySelectorAll('#template-filters .filter-pill').forEach((btn) => {
    btn.addEventListener('click', () => {
      currentTemplateFilter = btn.getAttribute('data-step-filter') || 'all';
      document.querySelectorAll('#template-filters .filter-pill').forEach((el) => {
        el.classList.toggle('active', el === btn);
      });
      renderTemplates();
    });
  });

  document.getElementById('access-key-save').addEventListener('click', () => {
    const val = document.getElementById('access-key-input').value.trim();
    setAccessKey(val);
    updateAccessChip();
    if (accessProtected) {
      setAccessBannerOpen(val.length === 0);
    }
    if (document.getElementById('query-input').value.trim()) {
      void runSearch();
    }
  });

  document.getElementById('access-key-clear').addEventListener('click', () => {
    setAccessKey('');
    document.getElementById('access-key-input').value = '';
    updateAccessChip();
    if (accessProtected) {
      showAccessBanner();
    }
  });

  const accessCloseBtn = document.getElementById('access-key-close');
  if (accessCloseBtn) {
    accessCloseBtn.addEventListener('click', () => {
      setAccessBannerOpen(false);
      const chip = document.getElementById('access-chip');
      if (chip) chip.focus();
    });
  }

  document.getElementById('add-constraint-btn').addEventListener('click', () => {
    if (constraints.length < MAX_CONSTRAINTS) {
      constraints.push({ text: '', a: 'unchecked', b: 'unchecked' });
      renderConstraints();
    }
  });

  document.getElementById('reset-constraints-btn').addEventListener('click', () => {
    constraints = createDefaultConstraints();
    renderConstraints();
  });

  document.getElementById('counter-input').addEventListener('input', updateCounter);
  document.getElementById('clear-counter-btn').addEventListener('click', () => {
    document.getElementById('counter-input').value = '';
    updateCounter();
  });

  document.getElementById('linter-input').addEventListener('input', updateLinter);
  document.getElementById('clear-linter-btn').addEventListener('click', () => {
    document.getElementById('linter-input').value = '';
    updateLinter();
  });

  document.addEventListener('click', (event) => {
    const strip = document.getElementById('health-strip');
    if (!strip || !strip.classList.contains('expanded')) return;
    if (strip.contains(event.target)) return;
    const toggleBtn = strip.querySelector('.health-summary-toggle');
    const chevronEl = strip.querySelector('.health-chevron');
    if (toggleBtn && chevronEl) {
      setHealthExpanded(strip, toggleBtn, chevronEl, false);
    }
  });

  document.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape') return;
    const strip = document.getElementById('health-strip');
    if (strip && strip.classList.contains('expanded')) {
      const toggleBtn = strip.querySelector('.health-summary-toggle');
      const chevronEl = strip.querySelector('.health-chevron');
      if (toggleBtn && chevronEl) {
        setHealthExpanded(strip, toggleBtn, chevronEl, false);
        toggleBtn.focus();
      }
      return;
    }

    const banner = document.getElementById('access-banner');
    if (banner && !banner.classList.contains('hidden')) {
      setAccessBannerOpen(false);
      const chip = document.getElementById('access-chip');
      if (chip) chip.focus();
    }
  });
}

bindEvents();
renderLauncher();
renderIdleResults();
renderConstraints();
updateCounter();
updateLinter();
renderMistakes();
renderTemplates();
void loadHealth();
