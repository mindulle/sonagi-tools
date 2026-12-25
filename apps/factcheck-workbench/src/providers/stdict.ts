import type { Env, ProviderOptions, ProviderResult, StdictItem } from '../types';
import { safeHttpUrl, stripHtmlTags } from '../utils/html';

interface RawStdictSense {
  definition?: string;
  link?: string;
}

interface RawStdictEntry {
  word?: string;
  pos?: string;
  link?: string;
  sense?: RawStdictSense | RawStdictSense[];
}

interface StdictResponse {
  channel?: {
    item?: RawStdictEntry | RawStdictEntry[];
  };
}

function toArray<T>(value: T | T[] | undefined): T[] {
  if (!value) {
    return [];
  }
  return Array.isArray(value) ? value : [value];
}

export async function searchStdict(
  query: string,
  env: Env,
  options: ProviderOptions = {}
): Promise<ProviderResult<StdictItem>> {
  const trimmed = query.trim();
  const label = '국립국어원 표준국어대사전';
  const fallbackUrl = `https://kdict.korean.go.kr/standard/search/searchResult.do?searchKeyword=${encodeURIComponent(trimmed)}`;
  const fallbackLabel = '표준국어대사전에서 직접 검색';

  const apiKey = env.STDICT_API_KEY?.trim();
  if (!apiKey) {
    return {
      provider: 'stdict',
      label,
      status: 'unconfigured',
      items: [],
      fallbackUrl,
      fallbackLabel,
      message: 'STDICT_API_KEY가 설정되지 않았습니다.',
    };
  }

  if (!trimmed) {
    return {
      provider: 'stdict',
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
    const url = `https://kdict.korean.go.kr/standard/api/search.do?key=${encodeURIComponent(apiKey)}&req_type=json&q=${encodeURIComponent(trimmed)}&num=10`;
    const response = await fetchFn(url, {
      headers: {
        Accept: 'application/json',
        Referer: 'https://check.sonagi.space/',
      },
      signal: options.signal,
    });

    if (!response.ok) {
      return {
        provider: 'stdict',
        label,
        status: 'error',
        items: [],
        fallbackUrl,
        fallbackLabel,
        message: `표준국어대사전 API 오류 (HTTP ${response.status})`,
        elapsedMs: Date.now() - startedAt,
      };
    }

    const rawBody = await response.text();
    if (!rawBody.trim()) {
      return {
        provider: 'stdict',
        label,
        status: 'error',
        items: [],
        fallbackUrl,
        fallbackLabel,
        message: '표준국어대사전 API가 빈 응답을 반환했습니다.',
        elapsedMs: Date.now() - startedAt,
      };
    }

    const data = JSON.parse(rawBody) as StdictResponse;
    const rawItems = toArray(data.channel?.item);

    const items: StdictItem[] = rawItems
      .filter((entry) => Boolean(entry.word && entry.word.trim().length > 0))
      .slice(0, 5)
      .map((entry) => {
        const senses = toArray(entry.sense);
        const definitions = senses
          .map((s) => stripHtmlTags(s.definition ?? ''))
          .filter((def) => def.length > 0);
        const firstSenseLink = senses.find((s) => Boolean(s.link))?.link;
        const resolvedLink = safeHttpUrl(firstSenseLink) ?? safeHttpUrl(entry.link) ?? fallbackUrl;

        return {
          word: stripHtmlTags(entry.word ?? ''),
          pos: stripHtmlTags(entry.pos ?? ''),
          definitions,
          link: resolvedLink,
        };
      });

    return {
      provider: 'stdict',
      label,
      status: items.length > 0 ? 'live' : 'empty',
      items,
      fallbackUrl,
      fallbackLabel,
      message: items.length === 0 ? '일치하는 표제어가 없습니다.' : undefined,
      elapsedMs: Date.now() - startedAt,
    };
  } catch (err) {
    const message = err instanceof Error ? err.message : '표준국어대사전 요청 실패';
    return {
      provider: 'stdict',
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
