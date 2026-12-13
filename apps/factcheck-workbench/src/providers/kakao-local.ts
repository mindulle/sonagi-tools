import type { Env, KakaoPlace, ProviderOptions, ProviderResult } from '../types';
import { safeHttpUrl } from '../utils/html';

interface KakaoDocument {
  place_name?: string;
  category_name?: string;
  road_address_name?: string;
  address_name?: string;
  phone?: string;
  place_url?: string;
  x?: string;
  y?: string;
}

interface KakaoKeywordResponse {
  documents?: KakaoDocument[];
}

export async function searchKakaoLocal(
  query: string,
  env: Env,
  options: ProviderOptions = {}
): Promise<ProviderResult<KakaoPlace>> {
  const trimmed = query.trim();
  const label = '카카오 로컬 (공식 API)';
  const fallbackUrl = `https://map.kakao.com/?q=${encodeURIComponent(trimmed)}`;
  const fallbackLabel = '카카오맵에서 직접 검색';

  const apiKey = env.KAKAO_REST_API_KEY?.trim();
  if (!apiKey) {
    return {
      provider: 'kakao-local',
      label,
      status: 'unconfigured',
      items: [],
      fallbackUrl,
      fallbackLabel,
      message: 'KAKAO_REST_API_KEY가 설정되지 않았습니다.',
    };
  }

  if (!trimmed) {
    return {
      provider: 'kakao-local',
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
    const url = `https://dapi.kakao.com/v2/local/search/keyword.json?query=${encodeURIComponent(trimmed)}&size=5`;
    const response = await fetchFn(url, {
      headers: {
        Authorization: `KakaoAK ${apiKey}`,
        Accept: 'application/json',
      },
      signal: options.signal,
    });

    if (!response.ok) {
      return {
        provider: 'kakao-local',
        label,
        status: 'error',
        items: [],
        fallbackUrl,
        fallbackLabel,
        message: `Kakao Local API 오류 (HTTP ${response.status})`,
        elapsedMs: Date.now() - startedAt,
      };
    }

    const data = (await response.json()) as KakaoKeywordResponse;
    const documents = Array.isArray(data.documents) ? data.documents : [];

    const items: KakaoPlace[] = documents.slice(0, 5).map((doc) => ({
      placeName: (doc.place_name ?? '').trim(),
      category: (doc.category_name ?? '').trim(),
      roadAddress: (doc.road_address_name ?? '').trim(),
      address: (doc.address_name ?? '').trim(),
      phone: (doc.phone ?? '').trim(),
      placeUrl: safeHttpUrl(doc.place_url) ?? fallbackUrl,
      x: (doc.x ?? '').trim(),
      y: (doc.y ?? '').trim(),
    }));

    return {
      provider: 'kakao-local',
      label,
      status: items.length > 0 ? 'live' : 'empty',
      items,
      fallbackUrl,
      fallbackLabel,
      message: items.length === 0 ? '일치하는 장소 결과가 없습니다.' : undefined,
      elapsedMs: Date.now() - startedAt,
    };
  } catch (err) {
    const message = err instanceof Error ? err.message : 'Kakao Local 요청 실패';
    return {
      provider: 'kakao-local',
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
