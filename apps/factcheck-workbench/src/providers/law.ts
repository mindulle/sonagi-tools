import type { Env, LawItem, ProviderOptions, ProviderResult } from '../types';
import { safeHttpUrl } from '../utils/html';

interface RawLawEntry {
  법령명한글?: string;
  소관부처명?: string;
  공포일자?: string;
  시행일자?: string;
  제개정구분명?: string;
  법령구분명?: string;
  법령상세링크?: string;
}

interface LawSearchResponse {
  LawSearch?: {
    law?: RawLawEntry | RawLawEntry[];
  };
}

function formatLawDate(raw: string | undefined): string {
  const digits = (raw ?? '').trim();
  if (/^\d{8}$/.test(digits)) {
    return `${digits.slice(0, 4)}-${digits.slice(4, 6)}-${digits.slice(6, 8)}`;
  }
  return digits;
}

function normalizeLawArray(raw: RawLawEntry | RawLawEntry[] | undefined): RawLawEntry[] {
  if (!raw) {
    return [];
  }
  return Array.isArray(raw) ? raw : [raw];
}

export async function searchLaw(
  query: string,
  env: Env,
  options: ProviderOptions = {}
): Promise<ProviderResult<LawItem>> {
  const trimmed = query.trim();
  const label = '국가법령정보센터 (법제처 DRF)';
  const fallbackUrl = `https://www.law.go.kr/lsSc.do?query=${encodeURIComponent(trimmed)}`;
  const fallbackLabel = '국가법령정보센터에서 직접 검색';

  const oc = env.LAW_OC?.trim();
  if (!oc) {
    return {
      provider: 'law',
      label,
      status: 'unconfigured',
      items: [],
      fallbackUrl,
      fallbackLabel,
      message: 'LAW_OC가 설정되지 않았습니다.',
    };
  }

  if (!trimmed) {
    return {
      provider: 'law',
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
    const url = `https://www.law.go.kr/DRF/lawSearch.do?OC=${encodeURIComponent(oc)}&target=law&type=JSON&query=${encodeURIComponent(trimmed)}&display=5`;
    const response = await fetchFn(url, {
      headers: {
        Accept: 'application/json',
      },
      signal: options.signal,
    });

    if (!response.ok) {
      return {
        provider: 'law',
        label,
        status: 'error',
        items: [],
        fallbackUrl,
        fallbackLabel,
        message: `국가법령정보센터 API 오류 (HTTP ${response.status})`,
        elapsedMs: Date.now() - startedAt,
      };
    }

    const data = (await response.json()) as LawSearchResponse;
    const rawEntries = normalizeLawArray(data.LawSearch?.law);

    const items: LawItem[] = rawEntries
      .filter((entry) => Boolean(entry.법령명한글 && entry.법령명한글.trim().length > 0))
      .slice(0, 5)
      .map((entry) => ({
        lawName: (entry.법령명한글 ?? '').trim(),
        ministry: (entry.소관부처명 ?? '').trim(),
        promulgationDate: formatLawDate(entry.공포일자),
        enforcementDate: formatLawDate(entry.시행일자),
        revisionType: (entry.제개정구분명 ?? '').trim(),
        lawType: (entry.법령구분명 ?? '').trim(),
        detailUrl: safeHttpUrl(entry.법령상세링크, 'https://www.law.go.kr') ?? fallbackUrl,
      }));

    return {
      provider: 'law',
      label,
      status: items.length > 0 ? 'live' : 'empty',
      items,
      fallbackUrl,
      fallbackLabel,
      message: items.length === 0 ? '일치하는 현행 법령이 없습니다.' : undefined,
      elapsedMs: Date.now() - startedAt,
    };
  } catch (err) {
    const message = err instanceof Error ? err.message : '국가법령정보센터 요청 실패';
    return {
      provider: 'law',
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
