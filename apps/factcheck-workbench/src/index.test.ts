import { describe, expect, it, vi } from 'vitest';
import { handleRequest } from './index';
import type { Env, HealthResponse } from './types';

describe('Worker HTTP router & Quota Guard', () => {
  it('returns /api/health with provider status and Cache-Control: no-store even when access key is set', async () => {
    const env: Env = {
      KAKAO_REST_API_KEY: 'k',
      WORKBENCH_ACCESS_KEY: 'secret-123',
    };
    const res = await handleRequest(new Request('https://factcheck.sonagi.space/api/health'), env);

    expect(res.status).toBe(200);
    expect(res.headers.get('Cache-Control')).toBe('no-store');

    const body = (await res.json()) as HealthResponse;
    expect(body.ok).toBe(true);
    expect(body.aiFree).toBe(true);
    expect(body.accessProtected).toBe(true);

    const providers = new Map(body.providers.map((p) => [p.id, p]));
    expect(providers.get('wikipedia')).toMatchObject({ configured: true, requiresKey: false });
    expect(providers.get('kakao-local')).toMatchObject({ configured: true, requiresKey: true });
    expect(providers.get('law')).toMatchObject({ configured: false, requiresKey: true });
    expect(providers.get('stdict')).toMatchObject({
      configured: false,
      requiresKey: true,
      docsUrl: 'https://kdict.korean.go.kr/standard/openapi/openApiInfo.do',
    });
    expect(providers.get('naver-search')).toMatchObject({ configured: false, requiresKey: true });
  });

  it('enforces X-Workbench-Key when WORKBENCH_ACCESS_KEY is configured', async () => {
    const env: Env = { WORKBENCH_ACCESS_KEY: 'top-secret-key' };
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(new Response(JSON.stringify({ query: { search: [] } }), { status: 200 }))
    );

    const missingKeyRes = await handleRequest(
      new Request('https://factcheck.sonagi.space/api/wiki?q=경복궁'),
      env,
      fetchMock
    );
    expect(missingKeyRes.status).toBe(401);

    const wrongKeyRes = await handleRequest(
      new Request('https://factcheck.sonagi.space/api/wiki?q=경복궁', {
        headers: { 'X-Workbench-Key': 'wrong-key' },
      }),
      env,
      fetchMock
    );
    expect(wrongKeyRes.status).toBe(401);

    const validKeyRes = await handleRequest(
      new Request('https://factcheck.sonagi.space/api/wiki?q=경복궁', {
        headers: { 'X-Workbench-Key': 'top-secret-key' },
      }),
      env,
      fetchMock
    );
    expect(validKeyRes.status).toBe(200);
  });

  it('allows open access when WORKBENCH_ACCESS_KEY is unset', async () => {
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(new Response(JSON.stringify({ query: { search: [] } }), { status: 200 }))
    );
    const res = await handleRequest(
      new Request('http://localhost:8787/api/wiki?q=경복궁'),
      {},
      fetchMock
    );
    expect(res.status).toBe(200);
  });

  it('returns 400 when q is missing and 405 for non-GET API requests', async () => {
    const missingQ = await handleRequest(new Request('http://localhost:8787/api/search'), {});
    expect(missingQ.status).toBe(400);

    const postReq = await handleRequest(
      new Request('http://localhost:8787/api/search?q=test', { method: 'POST' }),
      {}
    );
    expect(postReq.status).toBe(405);
  });

  it('delegates non-API requests to ASSETS binding', async () => {
    const assetsFetch = vi.fn(() =>
      Promise.resolve(new Response('<html>ok</html>', { status: 200 }))
    );
    const res = await handleRequest(new Request('https://factcheck.sonagi.space/'), {
      ASSETS: { fetch: assetsFetch },
    });
    expect(res.status).toBe(200);
    expect(assetsFetch).toHaveBeenCalledTimes(1);
  });
});
