import type { ProviderOptions, ProviderResult, WikiArticle, WikiLang } from '../types';
import { safeHttpUrl, stripHtmlTags } from '../utils/html';

const WIKI_USER_AGENT =
  'FactCheckWorkbench/0.1 (https://github.com/mindulle/sonagi-tools; AI-free primary-source lookup)';

interface MediaWikiSearchItem {
  title?: string;
  snippet?: string;
}

interface MediaWikiSearchResponse {
  query?: {
    search?: MediaWikiSearchItem[];
  };
}

interface WikiSummaryResponse {
  title?: string;
  extract?: string;
  content_urls?: {
    desktop?: {
      page?: string;
    };
  };
}

interface MediaWikiExtLinkEntry {
  url?: string;
  '*'?: string;
}

interface MediaWikiExtLinksPage {
  title?: string;
  extlinks?: MediaWikiExtLinkEntry[];
}

interface MediaWikiExtLinksResponse {
  query?: {
    pages?: Record<string, MediaWikiExtLinksPage> | MediaWikiExtLinksPage[];
  };
}

function buildFallbackUrl(query: string, lang: WikiLang): string {
  return `https://${lang}.wikipedia.org/w/index.php?search=${encodeURIComponent(query)}`;
}

function extractExternalLinks(data: MediaWikiExtLinksResponse | null): string[] {
  const pages = data?.query?.pages;
  if (!pages) {
    return [];
  }
  const pageList = Array.isArray(pages) ? pages : Object.values(pages);
  const seen = new Set<string>();
  const links: string[] = [];

  for (const page of pageList) {
    const extlinks = page?.extlinks;
    if (!Array.isArray(extlinks)) {
      continue;
    }
    for (const entry of extlinks) {
      const candidate = entry?.url ?? entry?.['*'];
      const normalized = safeHttpUrl(candidate);
      if (normalized && !seen.has(normalized)) {
        seen.add(normalized);
        links.push(normalized);
        if (links.length >= 5) {
          return links;
        }
      }
    }
  }
  return links;
}

async function fetchArticleDetails(
  title: string,
  snippet: string,
  lang: WikiLang,
  fetchFn: typeof fetch,
  signal?: AbortSignal
): Promise<WikiArticle> {
  const encodedTitle = encodeURIComponent(title.replace(/ /g, '_'));
  const summaryUrl = `https://${lang}.wikipedia.org/api/rest_v1/page/summary/${encodedTitle}`;
  const extlinksUrl = `https://${lang}.wikipedia.org/w/api.php?action=query&titles=${encodeURIComponent(title)}&prop=extlinks&ellimit=15&format=json&formatversion=2`;
  const headers = {
    'User-Agent': WIKI_USER_AGENT,
    Accept: 'application/json',
  };

  const [summaryRes, extlinksRes] = await Promise.allSettled([
    fetchFn(summaryUrl, { headers, signal }),
    fetchFn(extlinksUrl, { headers, signal }),
  ]);

  let resolvedTitle = title;
  let extract = stripHtmlTags(snippet);
  let canonicalUrl = `https://${lang}.wikipedia.org/wiki/${encodedTitle}`;

  if (summaryRes.status === 'fulfilled' && summaryRes.value.ok) {
    const summaryData = (await summaryRes.value.json()) as WikiSummaryResponse;
    if (summaryData.title) {
      resolvedTitle = summaryData.title;
    }
    if (summaryData.extract) {
      extract = summaryData.extract.trim();
    }
    const desktopUrl = safeHttpUrl(summaryData.content_urls?.desktop?.page);
    if (desktopUrl) {
      canonicalUrl = desktopUrl;
    }
  }

  let externalLinks: string[] = [];
  if (extlinksRes.status === 'fulfilled' && extlinksRes.value.ok) {
    const extlinksData = (await extlinksRes.value.json()) as MediaWikiExtLinksResponse;
    externalLinks = extractExternalLinks(extlinksData);
  }

  return {
    lang,
    title: resolvedTitle,
    extract,
    url: canonicalUrl,
    externalLinks,
  };
}

export async function searchWikipedia(
  query: string,
  lang: WikiLang = 'ko',
  options: ProviderOptions = {}
): Promise<ProviderResult<WikiArticle>> {
  const trimmed = query.trim();
  const label = lang === 'en' ? 'Wikipedia (EN)' : '위키백과 (KO)';
  const fallbackUrl = buildFallbackUrl(trimmed, lang);
  const fallbackLabel =
    lang === 'en' ? 'Wikipedia EN에서 직접 검색' : '한국어 위키백과에서 직접 검색';

  if (!trimmed) {
    return {
      provider: 'wikipedia',
      subType: lang,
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
    const searchUrl = `https://${lang}.wikipedia.org/w/api.php?action=query&list=search&srsearch=${encodeURIComponent(trimmed)}&srlimit=3&utf8=1&format=json`;
    const response = await fetchFn(searchUrl, {
      headers: {
        'User-Agent': WIKI_USER_AGENT,
        Accept: 'application/json',
      },
      signal: options.signal,
    });

    if (!response.ok) {
      return {
        provider: 'wikipedia',
        subType: lang,
        label,
        status: 'error',
        items: [],
        fallbackUrl,
        fallbackLabel,
        message: `Wikipedia API 오류 (HTTP ${response.status})`,
        elapsedMs: Date.now() - startedAt,
      };
    }

    const data = (await response.json()) as MediaWikiSearchResponse;
    const rawItems = data.query?.search ?? [];

    if (rawItems.length === 0) {
      return {
        provider: 'wikipedia',
        subType: lang,
        label,
        status: 'empty',
        items: [],
        fallbackUrl,
        fallbackLabel,
        message: '일치하는 위키백과 문서가 없습니다.',
        elapsedMs: Date.now() - startedAt,
      };
    }

    const topItems = rawItems
      .filter(
        (item): item is { title: string; snippet?: string } =>
          typeof item.title === 'string' && item.title.length > 0
      )
      .slice(0, 3);

    const articles = await Promise.all(
      topItems.map((item) =>
        fetchArticleDetails(item.title, item.snippet ?? '', lang, fetchFn, options.signal)
      )
    );

    return {
      provider: 'wikipedia',
      subType: lang,
      label,
      status: articles.length > 0 ? 'live' : 'empty',
      items: articles,
      fallbackUrl,
      fallbackLabel,
      elapsedMs: Date.now() - startedAt,
    };
  } catch (err) {
    const message = err instanceof Error ? err.message : 'Wikipedia 요청 실패';
    return {
      provider: 'wikipedia',
      subType: lang,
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
