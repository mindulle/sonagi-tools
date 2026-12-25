import { describe, expect, it, vi } from 'vitest';
import { searchKakaoLocal } from './kakao-local';
import { searchLaw } from './law';
import { searchNaver } from './naver-search';
import { runUnifiedSearch } from './search';
import { searchSearxng } from './searxng';
import { searchStdict } from './stdict';
import { searchWikipedia } from './wiki';

function jsonRes(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

function getRequestUrl(input: Parameters<typeof fetch>[0]): string {
  if (typeof input === 'string') {
    return input;
  }
  if (input instanceof URL) {
    return input.toString();
  }
  return input.url;
}

describe('Wikipedia provider', () => {
  it('parses search, REST summary, and extlinks with User-Agent header', async () => {
    const fetchMock = vi.fn<typeof fetch>((input, init) => {
      const url = getRequestUrl(input);
      const headers = new Headers(init?.headers);
      expect(headers.get('User-Agent')).toContain('FactCheckWorkbench');

      if (url.includes('list=search')) {
        return Promise.resolve(
          jsonRes({
            query: {
              search: [{ title: '경복궁', snippet: '조선의 법궁' }],
            },
          })
        );
      }
      if (url.includes('/api/rest_v1/page/summary/')) {
        return Promise.resolve(
          jsonRes({
            title: '경복궁',
            extract: '경복궁은 서울특별시 종로구에 있는 조선 시대의 법궁이다.',
            content_urls: {
              desktop: { page: 'https://ko.wikipedia.org/wiki/%EA%B2%BD%EB%B3%B5%EA%B6%81' },
            },
          })
        );
      }
      if (url.includes('prop=extlinks')) {
        return Promise.resolve(
          jsonRes({
            query: {
              pages: [
                {
                  title: '경복궁',
                  extlinks: [
                    { url: 'https://royal.khs.go.kr/' },
                    { '*': 'https://www.heritage.go.kr/' },
                    { url: 'javascript:alert(1)' },
                  ],
                },
              ],
            },
          })
        );
      }
      return Promise.resolve(jsonRes({}, 404));
    });

    const result = await searchWikipedia('경복궁', 'ko', { fetchFn: fetchMock });
    expect(result.status).toBe('live');
    expect(result.items).toHaveLength(1);
    expect(result.items[0].title).toBe('경복궁');
    expect(result.items[0].extract).toContain('조선 시대의 법궁');
    expect(result.items[0].externalLinks).toEqual([
      'https://royal.khs.go.kr/',
      'https://www.heritage.go.kr/',
    ]);
  });

  it('returns error status on HTTP failure', async () => {
    const fetchMock = vi.fn<typeof fetch>(() => Promise.resolve(jsonRes({ error: 'down' }, 503)));
    const result = await searchWikipedia('경복궁', 'ko', { fetchFn: fetchMock });
    expect(result.status).toBe('error');
    expect(result.message).toContain('503');
  });
});

describe('Kakao Local provider', () => {
  it('returns unconfigured fallback when key is missing', async () => {
    const result = await searchKakaoLocal('경복궁', {});
    expect(result.status).toBe('unconfigured');
    expect(result.fallbackUrl).toBe(`https://map.kakao.com/?q=${encodeURIComponent('경복궁')}`);
  });

  it('normalizes Kakao keyword search documents', async () => {
    const fetchMock = vi.fn<typeof fetch>((_input, init) => {
      const headers = new Headers(init?.headers);
      expect(headers.get('Authorization')).toBe('KakaoAK test-kakao-key');
      return Promise.resolve(
        jsonRes({
          documents: [
            {
              place_name: '경복궁',
              category_name: '여행 > 관광,명소 > 고궁',
              road_address_name: '서울 종로구 사직로 161',
              address_name: '서울 종로구 세종로 1-1',
              phone: '02-3700-3900',
              place_url: 'http://place.map.kakao.com/18619553',
              x: '126.977041',
              y: '37.579617',
            },
          ],
        })
      );
    });

    const result = await searchKakaoLocal(
      '경복궁',
      { KAKAO_REST_API_KEY: 'test-kakao-key' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('live');
    expect(result.items[0]).toEqual({
      placeName: '경복궁',
      category: '여행 > 관광,명소 > 고궁',
      roadAddress: '서울 종로구 사직로 161',
      address: '서울 종로구 세종로 1-1',
      phone: '02-3700-3900',
      placeUrl: 'http://place.map.kakao.com/18619553',
      x: '126.977041',
      y: '37.579617',
    });
  });
});

describe('Naver Search provider', () => {
  it('strips <b> tags and decodes HTML entities safely without XSS', async () => {
    const fetchMock = vi.fn<typeof fetch>((_input, init) => {
      const headers = new Headers(init?.headers);
      expect(headers.get('X-Naver-Client-Id')).toBe('naver-id');
      expect(headers.get('X-Naver-Client-Secret')).toBe('naver-secret');
      return Promise.resolve(
        jsonRes({
          items: [
            {
              title: '<b>경복궁</b> &amp; 국립고궁박물관 <script>alert(1)</script>',
              description: '조선의 <b>정궁</b> &quot;사직로&quot;',
              address: '서울특별시 종로구 세종로 1-1',
              roadAddress: '서울특별시 종로구 사직로 161',
              category: '문화,예술>궁궐',
              link: 'https://royal.khs.go.kr/',
            },
          ],
        })
      );
    });

    const result = await searchNaver(
      '경복궁',
      'local',
      { NAVER_CLIENT_ID: 'naver-id', NAVER_CLIENT_SECRET: 'naver-secret' },
      { fetchFn: fetchMock }
    );

    expect(result.status).toBe('live');
    expect(result.items[0].title).toBe('경복궁 & 국립고궁박물관 alert(1)');
    expect(result.items[0].title).not.toContain('<b>');
    expect(result.items[0].title).not.toContain('<script>');
    expect(result.items[0].description).toBe('조선의 정궁 "사직로"');
  });

  it('returns unconfigured fallback when keys are missing', async () => {
    const result = await searchNaver('경복궁', 'encyc', {});
    expect(result.status).toBe('unconfigured');
    expect(result.fallbackUrl).toContain('terms.naver.com');
  });
});

describe('National Law Information Center (law.go.kr) provider', () => {
  it('sends Referer, Accept, and browser-safe User-Agent headers and handles single-object LawSearch.law quirk', async () => {
    const fetchMock = vi.fn<typeof fetch>((_input, init) => {
      const headers = new Headers(init?.headers);
      expect(headers.get('Referer')).toBe('https://check.sonagi.space/');
      expect(headers.get('Accept')).toBe('application/json');
      expect(headers.get('User-Agent')).toContain('FactCheckWorkbench');

      return Promise.resolve(
        jsonRes({
          LawSearch: {
            law: {
              법령명한글: '개인정보 보호법',
              소관부처명: '개인정보보호위원회',
              공포일자: '20230314',
              시행일자: '20240315',
              제개정구분명: '일부개정',
              법령구분명: '법률',
              법령상세링크: '/LSW/lsInfoP.do?lsiSeq=248999',
            },
          },
        })
      );
    });

    const result = await searchLaw(
      '개인정보 보호법',
      { LAW_OC: 'test-oc' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('live');
    expect(result.items).toHaveLength(1);
    expect(result.items[0]).toEqual({
      lawName: '개인정보 보호법',
      ministry: '개인정보보호위원회',
      promulgationDate: '2023-03-14',
      enforcementDate: '2024-03-15',
      revisionType: '일부개정',
      lawType: '법률',
      detailUrl: 'https://www.law.go.kr/LSW/lsInfoP.do?lsiSeq=248999',
    });
  });

  it('uses valid HTTPS siteOrigin for Referer and falls back to default for non-HTTPS origins', async () => {
    const referers: Array<string | null> = [];
    const fetchMock = vi.fn<typeof fetch>((_input, init) => {
      referers.push(new Headers(init?.headers).get('Referer'));
      return Promise.resolve(jsonRes({ LawSearch: { law: [] } }));
    });

    await searchLaw(
      '도로교통법',
      { LAW_OC: 'test-oc' },
      { fetchFn: fetchMock, siteOrigin: 'https://custom.sonagi.space/api/law' }
    );
    await searchLaw(
      '도로교통법',
      { LAW_OC: 'test-oc' },
      { fetchFn: fetchMock, siteOrigin: 'http://localhost:8787' }
    );

    expect(referers).toEqual(['https://custom.sonagi.space/', 'https://check.sonagi.space/']);
  });

  it('surfaces law.go.kr API error payloads (result/msg) as status error instead of empty', async () => {
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(
        jsonRes({
          result: '필수입력요소 검증에 실패하였습니다.',
          msg: '기관/도메인 인증 실패',
        })
      )
    );

    const result = await searchLaw(
      '개인정보 보호법',
      { LAW_OC: 'test-oc' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('error');
    expect(result.items).toEqual([]);
    expect(result.message).toContain('필수입력요소 검증에 실패하였습니다.');
    expect(result.message).toContain('기관/도메인 인증 실패');
  });

  it('never leaks OC secret in detailUrl for DRF or query-containing links', async () => {
    const secretOc = 'super-secret-oc-12345';
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(
        jsonRes({
          LawSearch: {
            law: [
              {
                법령명한글: '개인정보 보호법',
                법령상세링크: `/DRF/lawService.do?OC=${secretOc}&target=law&MST=253527&type=HTML`,
              },
              {
                법령명한글: '도로교통법',
                법령상세링크: `/LSW/lsInfoP.do?OC=${secretOc}&lsiSeq=248999`,
              },
            ],
          },
        })
      )
    );

    const result = await searchLaw('법률', { LAW_OC: secretOc }, { fetchFn: fetchMock });
    expect(result.status).toBe('live');
    expect(result.items).toHaveLength(2);

    for (const item of result.items) {
      expect(item.detailUrl).not.toContain('OC=');
      expect(item.detailUrl).not.toContain('oc=');
      expect(item.detailUrl).not.toContain(secretOc);
    }

    expect(result.items[0].detailUrl).toBe(
      `https://www.law.go.kr/법령/${encodeURIComponent('개인정보 보호법')}`
    );
    expect(result.items[1].detailUrl).toBe('https://www.law.go.kr/LSW/lsInfoP.do?lsiSeq=248999');
  });

  it('handles array LawSearch.law responses', async () => {
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(
        jsonRes({
          LawSearch: {
            law: [
              { 법령명한글: '도로교통법', 법령상세링크: '/LSW/lsInfoP.do?lsiSeq=1' },
              { 법령명한글: '도로교통법 시행령', 법령상세링크: '/LSW/lsInfoP.do?lsiSeq=2' },
            ],
          },
        })
      )
    );

    const result = await searchLaw('도로교통법', { LAW_OC: 'test-oc' }, { fetchFn: fetchMock });
    expect(result.status).toBe('live');
    expect(result.items).toHaveLength(2);
  });

  it('returns unconfigured fallback when LAW_OC is missing', async () => {
    const result = await searchLaw('도로교통법', {});
    expect(result.status).toBe('unconfigured');
    expect(result.fallbackUrl).toContain('law.go.kr/lsSc.do');
  });
});

describe('NIKL Standard Korean Dictionary (stdict) provider', () => {
  it('calls migrated kdict endpoint with num=10 and Referer, handling single-object item and sense', async () => {
    const fetchMock = vi.fn<typeof fetch>((input, init) => {
      const url = new URL(getRequestUrl(input));
      const headers = new Headers(init?.headers);

      expect(`${url.origin}${url.pathname}`).toBe(
        'https://kdict.korean.go.kr/standard/api/search.do'
      );
      expect(url.searchParams.get('key')).toBe('test-stdict');
      expect(url.searchParams.get('req_type')).toBe('json');
      expect(url.searchParams.get('q')).toBe('갈무리');
      expect(url.searchParams.get('num')).toBe('10');
      expect(headers.get('Accept')).toBe('application/json');
      expect(headers.get('Referer')).toBe('https://check.sonagi.space/');

      return Promise.resolve(
        jsonRes({
          channel: {
            item: {
              word: '갈무리',
              pos: '명사',
              sense: {
                definition: '물건 따위를 잘 정리하거나 간수함.',
                link: 'https://kdict.korean.go.kr/standard/search/searchView.do?word_no=123',
              },
            },
          },
        })
      );
    });

    const result = await searchStdict(
      '갈무리',
      { STDICT_API_KEY: 'test-stdict' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('live');
    expect(result.items).toEqual([
      {
        word: '갈무리',
        pos: '명사',
        definitions: ['물건 따위를 잘 정리하거나 간수함.'],
        link: 'https://kdict.korean.go.kr/standard/search/searchView.do?word_no=123',
      },
    ]);
  });

  it('handles array channel.item, array sense, and slices to top 5 items', async () => {
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(
        jsonRes({
          channel: {
            item: [
              {
                word: '배',
                pos: '명사',
                sense: [
                  { definition: '사람이나 동물의 몸에서 위장 따위가 들어 있는 부분.' },
                  { definition: '배나무의 열매.' },
                ],
              },
              { word: '배2', pos: '명사', sense: { definition: '물 위에 떠서 다니는 탈것.' } },
              { word: '배3', pos: '명사', sense: { definition: '곱절.' } },
              { word: '배4', pos: '명사', sense: { definition: '네 번째 뜻.' } },
              { word: '배5', pos: '명사', sense: { definition: '다섯 번째 뜻.' } },
              { word: '배6', pos: '명사', sense: { definition: '여섯 번째 뜻.' } },
            ],
          },
        })
      )
    );

    const result = await searchStdict(
      '배',
      { STDICT_API_KEY: 'test-stdict' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('live');
    expect(result.items).toHaveLength(5);
    expect(result.items[0].definitions).toHaveLength(2);
  });

  it('returns a clear error instead of crashing when API returns an empty HTTP 200 body', async () => {
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(new Response('   \n', { status: 200 }))
    );

    const result = await searchStdict(
      '갈무리',
      { STDICT_API_KEY: 'test-stdict' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('error');
    expect(result.items).toEqual([]);
    expect(result.message).toContain('빈 응답');
    expect(result.message).not.toContain('Unexpected end of JSON input');
  });

  it('returns unconfigured fallback when STDICT_API_KEY is missing', async () => {
    const result = await searchStdict('갈무리', {});
    expect(result.status).toBe('unconfigured');
    expect(result.fallbackUrl).toBe(
      `https://kdict.korean.go.kr/standard/search/searchResult.do?searchKeyword=${encodeURIComponent('갈무리')}`
    );
  });
});

describe('SearXNG metasearch provider', () => {
  it('returns unconfigured Google-pure fallback when SEARXNG_BASE_URL is missing or blank', async () => {
    const missing = await searchSearxng('경복궁', {});
    expect(missing.status).toBe('unconfigured');
    expect(missing.items).toEqual([]);
    expect(missing.fallbackUrl).toBe(
      `https://www.google.com/search?q=${encodeURIComponent('경복궁')}&udm=14`
    );
    expect(missing.fallbackLabel).toBe('Google 순수 웹에서 직접 검색');

    const blank = await searchSearxng('경복궁', { SEARXNG_BASE_URL: '   ' });
    expect(blank.status).toBe('unconfigured');
  });

  it('parses raw metasearch JSON defensively (HTML cleanup, URL filter, dedupe, 8-item cap, 4-engine cap)', async () => {
    const fetchMock = vi.fn<typeof fetch>((input, init) => {
      const url = new URL(getRequestUrl(input));
      expect(`${url.origin}${url.pathname}`).toBe('https://searxng.example.com/search');
      expect(url.searchParams.get('q')).toBe('경복궁');
      expect(url.searchParams.get('format')).toBe('json');
      expect(url.searchParams.get('safesearch')).toBe('0');

      const headers = new Headers(init?.headers);
      expect(headers.get('Accept')).toBe('application/json');
      expect(headers.get('Authorization')).toBe('Bearer test-token');

      const results = [
        {
          title: '<b>경복궁</b> &amp; 국립고궁박물관',
          url: 'https://royal.khs.go.kr/',
          content: '<p>조선의 <b>정궁</b> 안내</p>',
          engines: ['google', 'bing', 'google', 'duckduckgo', 'wikipedia', 'brave'],
          publishedDate: '2024-05-01T00:00:00',
        },
        {
          title: '중복 결과',
          url: 'https://royal.khs.go.kr',
          content: 'duplicate',
          engines: ['google'],
        },
        {
          title: '자바스크립트 URL',
          url: 'javascript:alert(1)',
          content: 'xss',
          engines: ['google'],
        },
        {
          title: '상대 경로',
          url: '/no-protocol',
          content: 'relative',
          engines: ['google'],
        },
        ...Array.from({ length: 10 }, (_unused, index) => ({
          title: `결과 ${index}`,
          url: `https://example.com/page-${index}`,
          content: `스니펫 ${index}`,
          engines: ['bing'],
        })),
      ];

      return Promise.resolve(jsonRes({ results }));
    });

    const result = await searchSearxng(
      '경복궁',
      {
        SEARXNG_BASE_URL: 'https://searxng.example.com/',
        SEARXNG_AUTH_TOKEN: ' test-token ',
      },
      { fetchFn: fetchMock }
    );

    expect(result.provider).toBe('searxng');
    expect(result.status).toBe('live');
    expect(result.items).toHaveLength(8);
    expect(result.items[0]).toEqual({
      title: '경복궁 & 국립고궁박물관',
      url: 'https://royal.khs.go.kr/',
      content: '조선의 정궁 안내',
      engines: ['google', 'bing', 'duckduckgo', 'wikipedia'],
      publishedDate: '2024-05-01T00:00:00',
    });
    expect(result.items[1].url).toBe('https://example.com/page-0');
    expect(result.items.every((item) => item.url.startsWith('https://'))).toBe(true);
  });

  it('omits the Authorization header without a token and returns empty status for 0 results', async () => {
    const fetchMock = vi.fn<typeof fetch>((_input, init) => {
      expect(new Headers(init?.headers).get('Authorization')).toBeNull();
      return Promise.resolve(jsonRes({ results: [] }));
    });

    const result = await searchSearxng(
      '존재하지않는검색어',
      { SEARXNG_BASE_URL: 'https://searxng.example.com' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('empty');
    expect(result.items).toEqual([]);
  });

  it('returns a generic error without leaking the base URL or auth token on HTTP failure', async () => {
    const baseUrl = 'https://private-searxng.example.net';
    const fetchMock = vi.fn<typeof fetch>(() => Promise.resolve(jsonRes({ error: 'down' }, 503)));

    const result = await searchSearxng(
      '테스트',
      { SEARXNG_BASE_URL: baseUrl, SEARXNG_AUTH_TOKEN: 'secret-token' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('error');
    expect(result.items).toEqual([]);
    expect(result.message).toContain('503');
    expect(result.message).not.toContain('private-searxng');
    expect(result.message).not.toContain('secret-token');
  });

  it('returns a generic error without leaking the base URL on network failure', async () => {
    const baseUrl = 'https://private-searxng.example.net';
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.reject(new Error(`connect ECONNREFUSED ${baseUrl}`))
    );

    const result = await searchSearxng(
      '테스트',
      { SEARXNG_BASE_URL: baseUrl },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('error');
    expect(result.message).not.toContain('private-searxng');
  });

  it('rejects non-http(s) base URLs without calling fetch', async () => {
    const fetchMock = vi.fn<typeof fetch>(() => Promise.resolve(jsonRes({ results: [] })));
    const result = await searchSearxng(
      '테스트',
      { SEARXNG_BASE_URL: 'ftp://searxng.example.com' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('error');
    expect(result.message).not.toContain('ftp://');
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('returns error when the instance responds with non-JSON output', async () => {
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(new Response('<html>not json</html>', { status: 200 }))
    );
    const result = await searchSearxng(
      '테스트',
      { SEARXNG_BASE_URL: 'https://searxng.example.com' },
      { fetchFn: fetchMock }
    );
    expect(result.status).toBe('error');
    expect(result.message).not.toContain('searxng.example.com');
  });
});

describe('Unified search orchestrator', () => {
  it('isolates a timed-out upstream provider without blocking other providers', async () => {
    const fetchMock = vi.fn<typeof fetch>((input, init) => {
      const url = getRequestUrl(input);
      if (url.includes('dapi.kakao.com')) {
        return new Promise((_resolve, reject) => {
          init?.signal?.addEventListener('abort', () => {
            reject(new Error('Aborted due to timeout'));
          });
        });
      }
      if (url.includes('wikipedia.org') && url.includes('list=search')) {
        return Promise.resolve(
          jsonRes({ query: { search: [{ title: '서울역', snippet: '철도역' }] } })
        );
      }
      if (url.includes('/api/rest_v1/page/summary/')) {
        return Promise.resolve(
          jsonRes({
            title: '서울역',
            extract: '서울특별시 용산구와 중구에 걸쳐 있는 철도역이다.',
            content_urls: { desktop: { page: 'https://ko.wikipedia.org/wiki/서울역' } },
          })
        );
      }
      if (url.includes('prop=extlinks')) {
        return Promise.resolve(jsonRes({ query: { pages: [] } }));
      }
      return Promise.resolve(jsonRes({}, 404));
    });

    const response = await runUnifiedSearch(
      '서울역',
      'place',
      { KAKAO_REST_API_KEY: 'slow-key' },
      { fetchFn: fetchMock, timeoutMs: 40 }
    );

    const kakao = response.results.find((r) => r.provider === 'kakao-local');
    const wiki = response.results.find((r) => r.provider === 'wikipedia');

    expect(kakao?.status).toBe('error');
    expect(wiki?.status).toBe('live');
    expect(response.verifiedSourceCount).toBe(1);
    expect(
      response.launcherUrls.some((l) => l.id === 'google-pure' && l.url.includes('&udm=14'))
    ).toBe(true);
  });

  it('includes honest fallback notice when no official sources match', async () => {
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(jsonRes({ query: { search: [] } }))
    );
    const response = await runUnifiedSearch(
      '존재하지않는고유명사xyz',
      'korean',
      {},
      { fetchFn: fetchMock }
    );

    expect(response.verifiedSourceCount).toBe(0);
    expect(response.notice).toContain('cannot be verified from official sources');
  });

  const presets = ['place', 'law', 'korean', 'tech', 'all'] as const;
  for (const preset of presets) {
    it(`includes the searxng provider in the ${preset} preset`, async () => {
      const fetchMock = vi.fn<typeof fetch>(() => Promise.resolve(jsonRes({ results: [] })));
      const response = await runUnifiedSearch('테스트', preset, {}, { fetchFn: fetchMock });
      expect(response.results.some((result) => result.provider === 'searxng')).toBe(true);
    });
  }
});
