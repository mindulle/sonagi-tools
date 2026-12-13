import { isAccessProtected, isAuthorizedRequest } from './auth';
import { normalizePreset } from './launcher';
import { searchKakaoLocal } from './providers/kakao-local';
import { searchLaw } from './providers/law';
import { normalizeNaverType, searchNaver } from './providers/naver-search';
import { runUnifiedSearch } from './providers/search';
import { searchSearxng } from './providers/searxng';
import { searchStdict } from './providers/stdict';
import { searchWikipedia } from './providers/wiki';
import type { Env, ExecutionContext, HealthResponse, WikiLang } from './types';

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      'Content-Type': 'application/json; charset=utf-8',
      'Cache-Control': 'no-store',
      'X-Content-Type-Options': 'nosniff',
    },
  });
}

function buildHealthResponse(env: Env): HealthResponse {
  return {
    ok: true,
    aiFree: true,
    accessProtected: isAccessProtected(env),
    providers: [
      {
        id: 'wikipedia',
        label: 'Wikipedia (KO/EN)',
        configured: true,
        requiresKey: false,
        docsUrl: 'https://www.mediawiki.org/wiki/API:Main_page',
      },
      {
        id: 'kakao-local',
        label: '카카오 로컬 API',
        configured: Boolean(env.KAKAO_REST_API_KEY?.trim()),
        requiresKey: true,
        docsUrl: 'https://developers.kakao.com/docs/latest/ko/local/dev-guide',
      },
      {
        id: 'naver-search',
        label: '네이버 Open API',
        configured: Boolean(env.NAVER_CLIENT_ID?.trim() && env.NAVER_CLIENT_SECRET?.trim()),
        requiresKey: true,
        docsUrl: 'https://developers.naver.com/docs/serviceapi/search/local/local.md',
      },
      {
        id: 'law',
        label: '국가법령정보센터 DRF',
        configured: Boolean(env.LAW_OC?.trim()),
        requiresKey: true,
        docsUrl: 'https://open.law.go.kr/LSO/openApi/guideList.do',
      },
      {
        id: 'stdict',
        label: '국립국어원 표준국어대사전',
        configured: Boolean(env.STDICT_API_KEY?.trim()),
        requiresKey: true,
        docsUrl: 'https://kdict.korean.go.kr/standard/openapi/openApiInfo.do',
      },
      {
        id: 'searxng',
        label: '자체 SearXNG 메타검색',
        configured: Boolean(env.SEARXNG_BASE_URL?.trim()),
        requiresKey: true,
        docsUrl: 'https://docs.searxng.org/dev/search_api.html',
      },
    ],
  };
}

function normalizeWikiLang(raw: string | null): WikiLang {
  return raw === 'en' ? 'en' : 'ko';
}

function getRequiredQuery(url: URL): string | null {
  const q = url.searchParams.get('q')?.trim() ?? '';
  return q.length > 0 ? q : null;
}

export async function handleRequest(
  request: Request,
  env: Env,
  fetchFn?: typeof fetch
): Promise<Response> {
  const url = new URL(request.url);
  const { pathname } = url;

  if (pathname.startsWith('/api/')) {
    if (request.method !== 'GET') {
      return jsonResponse({ error: 'Method Not Allowed' }, 405);
    }

    if (pathname === '/api/health') {
      return jsonResponse(buildHealthResponse(env));
    }

    if (!isAuthorizedRequest(request, env)) {
      return jsonResponse(
        {
          error: 'Unauthorized',
          code: 'ACCESS_KEY_REQUIRED',
          message: '유효한 X-Workbench-Key 헤더가 필요합니다.',
        },
        401
      );
    }

    if (pathname === '/api/search') {
      const q = getRequiredQuery(url);
      if (!q) {
        return jsonResponse({ error: 'Query parameter "q" is required.' }, 400);
      }
      const preset = normalizePreset(url.searchParams.get('preset'));
      const data = await runUnifiedSearch(q, preset, env, { fetchFn, siteOrigin: url.origin });
      return jsonResponse(data);
    }

    if (pathname === '/api/wiki') {
      const q = getRequiredQuery(url);
      if (!q) {
        return jsonResponse({ error: 'Query parameter "q" is required.' }, 400);
      }
      const lang = normalizeWikiLang(url.searchParams.get('lang'));
      const data = await searchWikipedia(q, lang, {
        fetchFn,
        signal: AbortSignal.timeout(5000),
      });
      return jsonResponse(data);
    }

    if (pathname === '/api/kakao-local') {
      const q = getRequiredQuery(url);
      if (!q) {
        return jsonResponse({ error: 'Query parameter "q" is required.' }, 400);
      }
      const data = await searchKakaoLocal(q, env, {
        fetchFn,
        signal: AbortSignal.timeout(5000),
      });
      return jsonResponse(data);
    }

    if (pathname === '/api/naver-search') {
      const q = getRequiredQuery(url);
      if (!q) {
        return jsonResponse({ error: 'Query parameter "q" is required.' }, 400);
      }
      const type = normalizeNaverType(url.searchParams.get('type'));
      const data = await searchNaver(q, type, env, {
        fetchFn,
        signal: AbortSignal.timeout(5000),
      });
      return jsonResponse(data);
    }

    if (pathname === '/api/law') {
      const q = getRequiredQuery(url);
      if (!q) {
        return jsonResponse({ error: 'Query parameter "q" is required.' }, 400);
      }
      const data = await searchLaw(q, env, {
        fetchFn,
        signal: AbortSignal.timeout(5000),
        siteOrigin: url.origin,
      });
      return jsonResponse(data);
    }

    if (pathname === '/api/stdict') {
      const q = getRequiredQuery(url);
      if (!q) {
        return jsonResponse({ error: 'Query parameter "q" is required.' }, 400);
      }
      const data = await searchStdict(q, env, {
        fetchFn,
        signal: AbortSignal.timeout(5000),
      });
      return jsonResponse(data);
    }

    if (pathname === '/api/searxng') {
      const q = getRequiredQuery(url);
      if (!q) {
        return jsonResponse({ error: 'Query parameter "q" is required.' }, 400);
      }
      const data = await searchSearxng(q, env, {
        fetchFn,
        signal: AbortSignal.timeout(5000),
      });
      return jsonResponse(data);
    }

    return jsonResponse({ error: 'Not Found' }, 404);
  }

  if (env.ASSETS) {
    return env.ASSETS.fetch(request);
  }

  return new Response('Not Found', { status: 404 });
}

export default {
  async fetch(request: Request, env: Env, _ctx: ExecutionContext): Promise<Response> {
    return handleRequest(request, env);
  },
};
