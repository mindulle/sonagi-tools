const STORAGE_ACCESS_KEY = 'fcw_access_key';
const MAX_CONSTRAINTS = 6;
const STATES = ['unchecked', 'pass', 'fail'];
const STATE_LABELS = {
  unchecked: '미확인',
  pass: '지킴',
  fail: '위반',
};

const PRESET_DEFAULT_IDS = {
  all: new Set(['google-pure', 'naver-map', 'law-go-kr', 'stdict', 'wiki-ko']),
  place: new Set(['google-pure', 'naver-map', 'kakao-map']),
  law: new Set(['google-pure', 'law-go-kr', 'wiki-ko']),
  korean: new Set(['google-pure', 'stdict', 'encykorea', 'wiki-ko']),
  tech: new Set(['google-pure', 'wiki-en', 'wiki-ko']),
};

let currentPreset = 'all';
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
      url: `https://stdict.korean.go.kr/search/searchResult.do?searchKeyword=${encoded}`,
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
  const banner = document.getElementById('access-banner');
  const input = document.getElementById('access-key-input');
  banner.classList.remove('hidden');
  if (!input.value) {
    input.value = getAccessKey();
  }
}

function createEl(tag, className, text) {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (typeof text === 'string') el.textContent = text;
  return el;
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
    checkbox.checked = checkedLauncherIds.has(item.id);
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

function renderSearchResults(data) {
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
    const card = createEl('article', 'provider-card');
    const header = createEl('div', 'provider-card-header');
    const titleGroup = createEl('div', 'provider-title-group');
    titleGroup.append(createEl('h3', 'provider-title', result.label));

    const badge = statusBadgeInfo(result.status);
    titleGroup.append(createEl('span', `status-badge ${badge.cls}`, badge.text));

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

    container.append(card);
  }
}

async function runSearch(event) {
  if (event) event.preventDefault();
  const query = document.getElementById('query-input').value.trim();
  const submitBtn = document.getElementById('search-submit');
  const metaEl = document.getElementById('results-meta');
  const container = document.getElementById('results-container');
  const noticeEl = document.getElementById('results-notice');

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
      container.replaceChildren(
        createEl(
          'div',
          'empty-state',
          'Quota Guard가 활성화되어 있습니다. 상단 노란 배너에 X-Workbench-Key를 입력하고 저장하세요.'
        )
      );
      return;
    }

    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`);
    }

    const data = await response.json();
    renderSearchResults(data);
  } catch (err) {
    metaEl.textContent = '조회 오류';
    container.replaceChildren(
      createEl(
        'div',
        'empty-state',
        `API 요청 중 오류가 발생했습니다 (${err instanceof Error ? err.message : '알 수 없는 오류'}). Level 1 공식 사이트 런처를 사용하세요.`
      )
    );
  } finally {
    submitBtn.disabled = false;
  }
}

async function loadHealth() {
  const strip = document.getElementById('health-strip');
  try {
    const response = await fetch('/api/health', { headers: { Accept: 'application/json' } });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const data = await response.json();

    if (data.accessProtected) {
      showAccessBanner();
    }

    strip.replaceChildren();
    for (const provider of data.providers || []) {
      const text = provider.configured ? `${provider.label}: LIVE` : `${provider.label}: 키 미설정`;
      const cls = provider.configured ? 'health-pill live' : 'health-pill unconfigured';
      strip.append(createEl('span', cls, text));
    }
  } catch {
    strip.replaceChildren(createEl('span', 'health-pill muted', 'Level 1 오프라인 모드'));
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

function bindEvents() {
  document.getElementById('search-form').addEventListener('submit', runSearch);
  document.getElementById('query-input').addEventListener('input', renderLauncher);
  document.getElementById('open-selected-tabs').addEventListener('click', openSelectedLauncherTabs);

  document.querySelectorAll('.preset-tab').forEach((tab) => {
    tab.addEventListener('click', () => {
      const preset = tab.getAttribute('data-preset') || 'all';
      currentPreset = preset;
      checkedLauncherIds = new Set(PRESET_DEFAULT_IDS[preset] || PRESET_DEFAULT_IDS.all);

      document.querySelectorAll('.preset-tab').forEach((btn) => {
        const isActive = btn === tab;
        btn.classList.toggle('active', isActive);
        btn.setAttribute('aria-selected', String(isActive));
      });
      renderLauncher();
    });
  });

  document.getElementById('access-key-save').addEventListener('click', () => {
    const val = document.getElementById('access-key-input').value.trim();
    setAccessKey(val);
    if (document.getElementById('query-input').value.trim()) {
      void runSearch();
    }
  });

  document.getElementById('access-key-clear').addEventListener('click', () => {
    setAccessKey('');
    document.getElementById('access-key-input').value = '';
  });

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
}

bindEvents();
renderLauncher();
renderConstraints();
updateCounter();
void loadHealth();
