import type { Env, LawItem, ProviderOptions, ProviderResult } from '../types';
import { safeHttpUrl } from '../utils/html';

const DEFAULT_LAW_REFERER = 'https://check.sonagi.space/';
const LAW_USER_AGENT =
  'Mozilla/5.0 (compatible; FactCheckWorkbench/0.1; +https://check.sonagi.space/)';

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
  result?: string;
  msg?: string;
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

function resolveLawReferer(siteOrigin?: string): string {
  if (!siteOrigin) {
    return DEFAULT_LAW_REFERER;
  }
  try {
    const parsed = new URL(siteOrigin);
    if (parsed.protocol === 'https:') {
      return `${parsed.origin}/`;
    }
  } catch {
    // Fall back to default referer when siteOrigin is not a valid URL
  }
  return DEFAULT_LAW_REFERER;
}

function buildSafeLawDetailUrl(
  rawDetailLink: string | undefined,
  lawName: string,
  fallbackUrl: string
): string {
  const publicLawUrl = lawName
    ? `https://www.law.go.kr/법령/${encodeURIComponent(lawName)}`
    : fallbackUrl;

  const resolved = safeHttpUrl(rawDetailLink, 'https://www.law.go.kr');
  if (!resolved) {
    return publicLawUrl;
  }

  try {
    const parsed = new URL(resolved);
    if (parsed.pathname.toLowerCase().startsWith('/drf/')) {
      return publicLawUrl;
    }

    for (const key of Array.from(parsed.searchParams.keys())) {
      if (key.toLowerCase() === 'oc') {
        parsed.searchParams.delete(key);
      }
    }

    return parsed.toString();
  } catch {
    return publicLawUrl;
  }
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
  const referer = resolveLawReferer(options.siteOrigin);
  const startedAt = Date.now();

  try {
    const url = `https://www.law.go.kr/DRF/lawSearch.do?OC=${encodeURIComponent(oc)}&target=law&type=JSON&query=${encodeURIComponent(trimmed)}&display=5`;
    const response = await fetchFn(url, {
      headers: {
        Accept: 'application/json',
        Referer: referer,
        'User-Agent': LAW_USER_AGENT,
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

    if (!data.LawSearch) {
      const errorParts = [data.result, data.msg]
        .map((part) => (typeof part === 'string' ? part.trim() : ''))
        .filter((part) => part.length > 0);
      if (errorParts.length > 0) {
        return {
          provider: 'law',
          label,
          status: 'error',
          items: [],
          fallbackUrl,
          fallbackLabel,
          message: Array.from(new Set(errorParts)).join(' - '),
          elapsedMs: Date.now() - startedAt,
        };
      }
    }

    const rawEntries = normalizeLawArray(data.LawSearch?.law);

    const items: LawItem[] = rawEntries
      .filter((entry) => Boolean(entry.법령명한글 && entry.법령명한글.trim().length > 0))
      .slice(0, 5)
      .map((entry) => {
        const lawName = (entry.법령명한글 ?? '').trim();
        return {
          lawName,
          ministry: (entry.소관부처명 ?? '').trim(),
          promulgationDate: formatLawDate(entry.공포일자),
          enforcementDate: formatLawDate(entry.시행일자),
          revisionType: (entry.제개정구분명 ?? '').trim(),
          lawType: (entry.법령구분명 ?? '').trim(),
          detailUrl: buildSafeLawDetailUrl(entry.법령상세링크, lawName, fallbackUrl),
        };
      });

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
