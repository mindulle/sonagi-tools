import type { Env, NaverItem, NaverSearchType, ProviderOptions, ProviderResult } from '../types';
import { safeHttpUrl, stripHtmlTags } from '../utils/html';

interface RawNaverItem {
  title?: string;
  description?: string;
  address?: string;
  roadAddress?: string;
  category?: string;
  link?: string;
}

interface NaverSearchResponse {
  items?: RawNaverItem[];
}

const TYPE_LABELS: Record<NaverSearchType, string> = {
  local: '네이버 지역 (공식 API)',
  encyc: '네이버 백과사전 (공식 API)',
  webkr: '네이버 웹문서 (공식 API)',
};

export function normalizeNaverType(raw: string | null | undefined): NaverSearchType {
  if (raw === 'encyc' || raw === 'webkr' || raw === 'local') {
    return raw;
  }
  return 'local';
}

function buildFallbackUrl(query: string, type: NaverSearchType): string {
  const enc = encodeURIComponent(query);
  if (type === 'local') {
    return `https://map.naver.com/p/search/${enc}`;
  }
  if (type === 'encyc') {
    return `https://terms.naver.com/search.naver?query=${enc}`;
  }
  return `https://search.naver.com/search.naver?query=${enc}`;
}

export async function searchNaver(
  query: string,
  type: NaverSearchType,
  env: Env,
  options: ProviderOptions = {}
): Promise<ProviderResult<NaverItem>> {
  const trimmed = query.trim();
  const label = TYPE_LABELS[type];
  const fallbackUrl = buildFallbackUrl(trimmed, type);
  const fallbackLabel = type === 'local' ? '네이버 지도에서 직접 검색' : '네이버에서 직접 검색';

  const clientId = env.NAVER_CLIENT_ID?.trim();
  const clientSecret = env.NAVER_CLIENT_SECRET?.trim();
  if (!clientId || !clientSecret) {
    return {
      provider: 'naver-search',
      subType: type,
      label,
      status: 'unconfigured',
      items: [],
      fallbackUrl,
      fallbackLabel,
      message: 'NAVER_CLIENT_ID / NAVER_CLIENT_SECRET가 설정되지 않았습니다.',
    };
  }

  if (!trimmed) {
    return {
      provider: 'naver-search',
      subType: type,
      label,
      status: 'empty',
      items: [],
      fallbackUrl,
      fallbackLabel,
      message: '검색어를 입력하세요.',
    };
  }

  const fetchFn = options.fetchFn ?? fetch;
  const startedAt = Date.now();

  try {
    const url = `https://openapi.naver.com/v1/search/${type}.json?query=${encodeURIComponent(trimmed)}&display=5`;
    const response = await fetchFn(url, {
      headers: {
        'X-Naver-Client-Id': clientId,
        'X-Naver-Client-Secret': clientSecret,
        Accept: 'application/json',
      },
      signal: options.signal,
    });

    if (!response.ok) {
      return {
        provider: 'naver-search',
        subType: type,
        label,
        status: 'error',
        items: [],
        fallbackUrl,
        fallbackLabel,
        message: `Naver Open API 오류 (HTTP ${response.status})`,
        elapsedMs: Date.now() - startedAt,
      };
    }

    const data = (await response.json()) as NaverSearchResponse;
    const rawItems = Array.isArray(data.items) ? data.items : [];

    const items: NaverItem[] = rawItems.slice(0, 5).map((item) => ({
      type,
      title: stripHtmlTags(item.title ?? ''),
      description: stripHtmlTags(item.description ?? ''),
      address: stripHtmlTags(item.address ?? ''),
      roadAddress: stripHtmlTags(item.roadAddress ?? ''),
      category: stripHtmlTags(item.category ?? ''),
      link: safeHttpUrl(item.link) ?? fallbackUrl,
    }));

    return {
      provider: 'naver-search',
      subType: type,
      label,
      status: items.length > 0 ? 'live' : 'empty',
      items,
      fallbackUrl,
      fallbackLabel,
      message: items.length === 0 ? '일치하는 네이버 검색 결과가 없습니다.' : undefined,
      elapsedMs: Date.now() - startedAt,
    };
  } catch (err) {
    const message = err instanceof Error ? err.message : 'Naver Open API 요청 실패';
    return {
      provider: 'naver-search',
      subType: type,
      label,
      status: 'error',
      items: [],
      fallbackUrl,
      fallbackLabel,
      message,
      elapsedMs: Date.now() - startedAt,
    };
  }
}
