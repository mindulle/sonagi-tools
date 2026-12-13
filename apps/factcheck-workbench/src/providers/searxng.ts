import type { Env, ProviderOptions, ProviderResult, SearxngItem } from '../types';
import { safeHttpUrl, stripHtmlTags } from '../utils/html';

/**
 * Strictly 0% AI provider: raw SearXNG metasearch JSON (`format=json`) only.
 * Results are never summarized, rewritten, or re-ranked — titles, snippets,
 * URLs, and engine names are passed through after defensive sanitizing.
 */

interface RawSearxngItem {
  title?: unknown;
  url?: unknown;
  content?: unknown;
  engines?: unknown;
  engine?: unknown;
  publishedDate?: unknown;
}

interface SearxngSearchResponse {
  results?: unknown;
}

const LABEL = '자체 SearXNG 메타검색 (다중 엔진)';
const FALLBACK_LABEL = 'Google 순수 웹에서 직접 검색';
const MAX_ITEMS = 8;
const MAX_ENGINES_PER_ITEM = 4;

function buildFallbackUrl(query: string): string {
  return `https://www.google.com/search?q=${encodeURIComponent(query.trim())}&udm=14`;
}

function normalizeBaseUrl(raw: string | undefined): string | null {
  const trimmed = raw?.trim();
  if (!trimmed) {
    return null;
  }
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return null;
    }
    return parsed.toString().replace(/\/+$/, '');
  } catch {
    return null;
  }
}

function normalizeEngines(raw: unknown): string[] {
  const candidates = Array.isArray(raw) ? raw : typeof raw === 'string' ? raw.split(/[,\s]+/) : [];
  const seen = new Set<string>();
  const engines: string[] = [];

  for (const candidate of candidates) {
    if (typeof candidate !== 'string') {
      continue;
    }
    const clean = stripHtmlTags(candidate);
    if (!clean) {
      continue;
    }
    const key = clean.toLowerCase();
    if (seen.has(key)) {
      continue;
    }
    seen.add(key);
    engines.push(clean);
    if (engines.length >= MAX_ENGINES_PER_ITEM) {
      break;
    }
  }

  return engines;
}

function normalizePublishedDate(raw: unknown): string | undefined {
  if (typeof raw !== 'string') {
    return undefined;
  }
  const clean = stripHtmlTags(raw);
  return clean.length > 0 ? clean : undefined;
}

function buildResult(
  status: ProviderResult<SearxngItem>['status'],
  items: SearxngItem[],
  fallbackUrl: string,
  message: string | undefined,
  elapsedMs: number
): ProviderResult<SearxngItem> {
  return {
    provider: 'searxng',
    label: LABEL,
    status,
    items,
    fallbackUrl,
    fallbackLabel: FALLBACK_LABEL,
    message,
    elapsedMs,
  };
}

export async function searchSearxng(
  query: string,
  env: Env,
  options: ProviderOptions = {}
): Promise<ProviderResult<SearxngItem>> {
  const trimmed = query.trim();
  const fallbackUrl = buildFallbackUrl(trimmed);

  const baseUrl = normalizeBaseUrl(env.SEARXNG_BASE_URL);
  if (!baseUrl) {
    const unconfigured = !env.SEARXNG_BASE_URL?.trim();
    return buildResult(
      unconfigured ? 'unconfigured' : 'error',
      [],
      fallbackUrl,
      unconfigured
        ? 'SEARXNG_BASE_URL이 설정되지 않았습니다.'
        : 'SEARXNG_BASE_URL이 올바른 http(s) URL이 아닙니다.',
      0
    );
  }

  if (!trimmed) {
    return buildResult('empty', [], fallbackUrl, '검색어를 입력하세요.', 0);
  }

  const fetchFn = options.fetchFn ?? fetch;
  const startedAt = Date.now();

  const headers: Record<string, string> = { Accept: 'application/json' };
  const authToken = env.SEARXNG_AUTH_TOKEN?.trim();
  if (authToken) {
    headers.Authorization = `Bearer ${authToken}`;
  }

  const searchUrl = `${baseUrl}/search?q=${encodeURIComponent(trimmed)}&format=json&safesearch=0&language=all`;

  try {
    const response = await fetchFn(searchUrl, { headers, signal: options.signal });

    if (!response.ok) {
      return buildResult(
        'error',
        [],
        fallbackUrl,
        `SearXNG 메타검색 오류 (HTTP ${response.status})`,
        Date.now() - startedAt
      );
    }

    let data: SearxngSearchResponse;
    try {
      data = (await response.json()) as SearxngSearchResponse;
    } catch {
      return buildResult(
        'error',
        [],
        fallbackUrl,
        'SearXNG 응답을 JSON으로 해석하지 못했습니다. 인스턴스 설정에서 format=json을 허용했는지 확인하세요.',
        Date.now() - startedAt
      );
    }

    const rawResults = Array.isArray(data?.results) ? (data.results as RawSearxngItem[]) : [];
    const seenUrls = new Set<string>();
    const items: SearxngItem[] = [];

    for (const raw of rawResults) {
      if (!raw || typeof raw !== 'object') {
        continue;
      }
      const url = safeHttpUrl(raw.url);
      if (!url || seenUrls.has(url)) {
        continue;
      }
      seenUrls.add(url);

      items.push({
        title: stripHtmlTags(typeof raw.title === 'string' ? raw.title : '') || url,
        url,
        content: stripHtmlTags(typeof raw.content === 'string' ? raw.content : ''),
        engines: normalizeEngines(raw.engines ?? raw.engine),
        publishedDate: normalizePublishedDate(raw.publishedDate),
      });

      if (items.length >= MAX_ITEMS) {
        break;
      }
    }

    return buildResult(
      items.length > 0 ? 'live' : 'empty',
      items,
      fallbackUrl,
      items.length > 0 ? undefined : '일치하는 SearXNG 메타검색 결과가 없습니다.',
      Date.now() - startedAt
    );
  } catch {
    // Never surface the upstream host, URL, or auth token in user-facing errors.
    return buildResult(
      'error',
      [],
      fallbackUrl,
      'SearXNG 메타검색 요청에 실패했습니다. 인스턴스 연결 상태를 확인하세요.',
      Date.now() - startedAt
    );
  }
}
