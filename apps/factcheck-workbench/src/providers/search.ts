import { buildLauncherUrls } from '../launcher';
import type { Env, PresetKey, ProviderId, ProviderResult, UnifiedSearchResponse } from '../types';
import { searchKakaoLocal } from './kakao-local';
import { searchLaw } from './law';
import { searchNaver } from './naver-search';
import { searchSearxng } from './searxng';
import { searchStdict } from './stdict';
import { searchWikipedia } from './wiki';

const DEFAULT_PROVIDER_TIMEOUT_MS = 5000;

interface ProviderTask {
  provider: ProviderId;
  subType?: string;
  label: string;
  fallbackUrl: string;
  fallbackLabel: string;
  run: (signal: AbortSignal) => Promise<ProviderResult>;
}

export interface UnifiedSearchOptions {
  fetchFn?: typeof fetch;
  timeoutMs?: number;
  siteOrigin?: string;
}

function createTimeoutSignal(timeoutMs: number): AbortSignal {
  if (typeof AbortSignal !== 'undefined' && typeof AbortSignal.timeout === 'function') {
    return AbortSignal.timeout(timeoutMs);
  }
  const controller = new AbortController();
  setTimeout(() => controller.abort(new Error('Provider request timed out')), timeoutMs);
  return controller.signal;
}

function buildTasksForPreset(
  query: string,
  preset: PresetKey,
  env: Env,
  fetchFn?: typeof fetch,
  siteOrigin?: string
): ProviderTask[] {
  const enc = encodeURIComponent(query);

  const wikiKo: ProviderTask = {
    provider: 'wikipedia',
    subType: 'ko',
    label: '위키백과 (KO)',
    fallbackUrl: `https://ko.wikipedia.org/w/index.php?search=${enc}`,
    fallbackLabel: '한국어 위키백과에서 직접 검색',
    run: (signal) => searchWikipedia(query, 'ko', { fetchFn, signal }),
  };

  const wikiEn: ProviderTask = {
    provider: 'wikipedia',
    subType: 'en',
    label: 'Wikipedia (EN)',
    fallbackUrl: `https://en.wikipedia.org/w/index.php?search=${enc}`,
    fallbackLabel: 'Wikipedia EN에서 직접 검색',
    run: (signal) => searchWikipedia(query, 'en', { fetchFn, signal }),
  };

  const kakaoLocal: ProviderTask = {
    provider: 'kakao-local',
    label: '카카오 로컬 (공식 API)',
    fallbackUrl: `https://map.kakao.com/?q=${enc}`,
    fallbackLabel: '카카오맵에서 직접 검색',
    run: (signal) => searchKakaoLocal(query, env, { fetchFn, signal }),
  };

  const naverLocal: ProviderTask = {
    provider: 'naver-search',
    subType: 'local',
    label: '네이버 지역 (공식 API)',
    fallbackUrl: `https://map.naver.com/p/search/${enc}`,
    fallbackLabel: '네이버 지도에서 직접 검색',
    run: (signal) => searchNaver(query, 'local', env, { fetchFn, signal }),
  };

  const naverEncyc: ProviderTask = {
    provider: 'naver-search',
    subType: 'encyc',
    label: '네이버 백과사전 (공식 API)',
    fallbackUrl: `https://terms.naver.com/search.naver?query=${enc}`,
    fallbackLabel: '네이버에서 직접 검색',
    run: (signal) => searchNaver(query, 'encyc', env, { fetchFn, signal }),
  };

  const naverWebkr: ProviderTask = {
    provider: 'naver-search',
    subType: 'webkr',
    label: '네이버 웹문서 (공식 API)',
    fallbackUrl: `https://search.naver.com/search.naver?query=${enc}`,
    fallbackLabel: '네이버에서 직접 검색',
    run: (signal) => searchNaver(query, 'webkr', env, { fetchFn, signal }),
  };

  const lawTask: ProviderTask = {
    provider: 'law',
    label: '국가법령정보센터 (법제처 DRF)',
    fallbackUrl: `https://www.law.go.kr/lsSc.do?query=${enc}`,
    fallbackLabel: '국가법령정보센터에서 직접 검색',
    run: (signal) => searchLaw(query, env, { fetchFn, signal, siteOrigin }),
  };

  const searxngTask: ProviderTask = {
    provider: 'searxng',
    label: '자체 SearXNG 메타검색 (다중 엔진)',
    fallbackUrl: `https://www.google.com/search?q=${enc}&udm=14`,
    fallbackLabel: 'Google 순수 웹에서 직접 검색',
    run: (signal) => searchSearxng(query, env, { fetchFn, signal }),
  };

  const stdictTask: ProviderTask = {
    provider: 'stdict',
    label: '국립국어원 표준국어대사전',
    fallbackUrl: `https://kdict.korean.go.kr/standard/search/searchResult.do?searchKeyword=${enc}`,
    fallbackLabel: '표준국어대사전에서 직접 검색',
    run: (signal) => searchStdict(query, env, { fetchFn, signal }),
  };

  switch (preset) {
    case 'place':
      return [kakaoLocal, naverLocal, wikiKo, searxngTask];
    case 'law':
      return [lawTask, wikiKo, naverWebkr, searxngTask];
    case 'korean':
      return [stdictTask, wikiKo, naverEncyc, searxngTask];
    case 'tech':
      return [wikiEn, wikiKo, naverWebkr, searxngTask];
    case 'all':
    default:
      return [wikiKo, kakaoLocal, lawTask, stdictTask, naverLocal, naverWebkr, searxngTask];
  }
}

export async function runUnifiedSearch(
  query: string,
  preset: PresetKey,
  env: Env,
  options: UnifiedSearchOptions = {}
): Promise<UnifiedSearchResponse> {
  const trimmed = query.trim();
  const timeoutMs = options.timeoutMs ?? DEFAULT_PROVIDER_TIMEOUT_MS;
  const launcherUrls = buildLauncherUrls(trimmed, preset);

  if (!trimmed) {
    return {
      query: '',
      preset,
      aiFree: true,
      launcherUrls,
      results: [],
      verifiedSourceCount: 0,
      notice: '검증할 검색어를 입력하세요.',
    };
  }

  const tasks = buildTasksForPreset(trimmed, preset, env, options.fetchFn, options.siteOrigin);
  const settled = await Promise.allSettled(
    tasks.map((task) => task.run(createTimeoutSignal(timeoutMs)))
  );

  const results: ProviderResult[] = settled.map((outcome, index) => {
    const task = tasks[index];
    if (outcome.status === 'fulfilled') {
      return outcome.value;
    }
    const reason =
      outcome.reason instanceof Error ? outcome.reason.message : '요청 시간 초과 또는 오류';
    return {
      provider: task.provider,
      subType: task.subType,
      label: task.label,
      status: 'error',
      items: [],
      fallbackUrl: task.fallbackUrl,
      fallbackLabel: task.fallbackLabel,
      message: reason,
    };
  });

  const verifiedSourceCount = results.reduce(
    (sum, entry) => sum + (entry.status === 'live' ? entry.items.length : 0),
    0
  );

  const notice =
    verifiedSourceCount === 0
      ? '공식 API에서 직접 확인된 결과가 없습니다. 상단 1-Click 공식 사이트에서 직접 교차 확인하고, 근거가 없으면 "cannot be verified from official sources"로 솔직하게 기록하세요.'
      : undefined;

  return {
    query: trimmed,
    preset,
    aiFree: true,
    launcherUrls,
    results,
    verifiedSourceCount,
    notice,
  };
}
