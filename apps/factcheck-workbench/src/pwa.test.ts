import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { runInNewContext } from 'node:vm';
import { describe, expect, it, vi } from 'vitest';

const here = dirname(fileURLToPath(import.meta.url));
const publicDir = resolve(here, '..', 'public');

const html = readFileSync(resolve(publicDir, 'index.html'), 'utf-8');
const manifestRaw = readFileSync(resolve(publicDir, 'manifest.webmanifest'), 'utf-8');
const iconSvg = readFileSync(resolve(publicDir, 'icon.svg'), 'utf-8');
const swJs = readFileSync(resolve(publicDir, 'sw.js'), 'utf-8');

const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const EMOJI_PATTERN = /\p{Extended_Pictographic}/u;

function readPngDimensions(filePath: string): { width: number; height: number } {
  const buf = readFileSync(filePath);
  expect(buf.subarray(0, 8).equals(PNG_SIGNATURE)).toBe(true);
  expect(buf.subarray(12, 16).toString('ascii')).toBe('IHDR');
  return {
    width: buf.readUInt32BE(16),
    height: buf.readUInt32BE(20),
  };
}

interface ManifestIcon {
  src: string;
  sizes: string;
  type: string;
  purpose: string;
}

interface WebManifest {
  name: string;
  short_name: string;
  description: string;
  start_url: string;
  scope: string;
  display: string;
  background_color: string;
  theme_color: string;
  icons: ManifestIcon[];
}

describe('Fact-Check Workbench standalone PWA assets & manifest', () => {
  it('defines a valid WebAPK-grade manifest.webmanifest with required metadata and icons', () => {
    const manifest = JSON.parse(manifestRaw) as WebManifest;

    expect(manifest.name).toBe('Sonagi Factcheck Workbench');
    expect(manifest.short_name).toBe('Factcheck');
    expect(manifest.description).toBe('AI 0% 1차 출처 팩트체크 및 결정론 영문 린터 워크벤치');
    expect(manifest.start_url).toBe('/');
    expect(manifest.scope).toBe('/');
    expect(manifest.display).toBe('standalone');
    expect(manifest.background_color).toBe('#FAF9F6');
    expect(manifest.theme_color).toBe('#141821');

    expect(manifest.icons).toEqual([
      {
        src: '/icon.svg',
        sizes: 'any',
        type: 'image/svg+xml',
        purpose: 'any',
      },
      {
        src: '/icon-192.png',
        sizes: '192x192',
        type: 'image/png',
        purpose: 'any maskable',
      },
      {
        src: '/icon-512.png',
        sizes: '512x512',
        type: 'image/png',
        purpose: 'any maskable',
      },
    ]);

    for (const icon of manifest.icons) {
      const iconPath = resolve(publicDir, icon.src.replace(/^\//, ''));
      expect(existsSync(iconPath)).toBe(true);
    }
  });

  it('provides Mindulle Dark Ink rounded tile icon.svg and matching 192/512 PNG icons', () => {
    expect(iconSvg).toContain('fill="#141821"');
    expect(iconSvg).toContain('stroke="#F5F0E6"');
    expect(iconSvg).toContain('stroke-width="2"');
    expect(iconSvg).toContain('fill="#FFC852"');
    expect(iconSvg).toMatch(/<rect[^>]*rx="[^"]+"/);
    expect(iconSvg).toContain('<circle');
    expect(iconSvg).toContain('<line');
    expect(iconSvg).toContain('<path');

    expect(readPngDimensions(resolve(publicDir, 'icon-192.png'))).toEqual({
      width: 192,
      height: 192,
    });
    expect(readPngDimensions(resolve(publicDir, 'icon-512.png'))).toEqual({
      width: 512,
      height: 512,
    });
  });

  it('wires manifest, icon, apple-touch-icon, standalone meta tags, and SW registration in index.html', () => {
    expect(html).toContain('<link rel="manifest" href="/manifest.webmanifest" />');
    expect(html).toContain('<link rel="icon" href="/icon.svg" type="image/svg+xml" />');
    expect(html).toContain('<link rel="apple-touch-icon" href="/icon-192.png" />');
    expect(html).toContain('<meta name="theme-color" content="#141821" />');
    expect(html).toContain('<meta name="mobile-web-app-capable" content="yes" />');
    expect(html).toContain('<meta name="apple-mobile-web-app-capable" content="yes" />');
    expect(html).toContain("navigator.serviceWorker.register('/sw.js')");
  });

  it('contains zero color Unicode emojis in PWA assets', () => {
    expect(EMOJI_PATTERN.test(manifestRaw)).toBe(false);
    expect(EMOJI_PATTERN.test(iconSvg)).toBe(false);
    expect(EMOJI_PATTERN.test(swJs)).toBe(false);
  });
});

describe('Fact-Check Workbench pass-through service worker (sw.js)', () => {
  type EventHandler = (event: any) => void;

  function loadServiceWorker(fetchMock: typeof fetch) {
    const listeners = new Map<string, EventHandler>();
    const skipWaiting = vi.fn(() => Promise.resolve());
    const claim = vi.fn(() => Promise.resolve());

    const mockSelf = {
      location: new URL('https://check.sonagi.space/sw.js'),
      skipWaiting,
      clients: { claim },
      addEventListener(type: string, handler: EventHandler) {
        listeners.set(type, handler);
      },
    };

    runInNewContext(swJs, {
      self: mockSelf,
      fetch: fetchMock,
      Response,
      URL,
    });

    return { listeners, skipWaiting, claim };
  }

  it('never uses Cache Storage APIs to guarantee zero API caching', () => {
    expect(swJs).not.toMatch(/\bcaches\b/);
    expect(swJs).not.toContain('cache.put');
    expect(swJs).not.toContain('cache.add');
  });

  it('calls skipWaiting on install and clients.claim on activate', () => {
    const fetchMock = vi.fn<typeof fetch>();
    const { listeners, skipWaiting, claim } = loadServiceWorker(fetchMock);

    const installWaitUntil = vi.fn();
    listeners.get('install')?.({ waitUntil: installWaitUntil });
    expect(skipWaiting).toHaveBeenCalledTimes(1);
    expect(installWaitUntil).toHaveBeenCalledTimes(1);

    const activateWaitUntil = vi.fn();
    listeners.get('activate')?.({ waitUntil: activateWaitUntil });
    expect(claim).toHaveBeenCalledTimes(1);
    expect(activateWaitUntil).toHaveBeenCalledTimes(1);
  });

  it('ignores /api/*, non-GET, and cross-origin requests completely', () => {
    const fetchMock = vi.fn<typeof fetch>();
    const { listeners } = loadServiceWorker(fetchMock);
    const onFetch = listeners.get('fetch');
    expect(onFetch).toBeDefined();

    const ignoredRequests = [
      new Request('https://check.sonagi.space/api/health'),
      new Request('https://check.sonagi.space/api/search?q=test'),
      new Request('https://check.sonagi.space/api'),
      new Request('https://check.sonagi.space/index.html', { method: 'POST' }),
      new Request('https://en.wikipedia.org/api/rest_v1/page/summary/Test'),
    ];

    for (const request of ignoredRequests) {
      const respondWith = vi.fn();
      onFetch?.({ request, respondWith });
      expect(respondWith).not.toHaveBeenCalled();
    }

    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('passes through same-origin GET asset requests and returns 503 offline fallback on network failure', async () => {
    const okResponse = new Response('<html>ok</html>', { status: 200 });
    const fetchMock = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(okResponse)
      .mockRejectedValueOnce(new TypeError('Failed to fetch'));

    const { listeners } = loadServiceWorker(fetchMock);
    const onFetch = listeners.get('fetch');
    expect(onFetch).toBeDefined();

    const okRequest = new Request('https://check.sonagi.space/');
    let capturedPromise: Promise<Response> | undefined;
    onFetch?.({
      request: okRequest,
      respondWith(p: Promise<Response>) {
        capturedPromise = p;
      },
    });
    expect(capturedPromise).toBeDefined();
    expect(await capturedPromise).toBe(okResponse);
    expect(fetchMock).toHaveBeenCalledWith(okRequest);

    const navRequest = {
      url: 'https://check.sonagi.space/',
      method: 'GET',
      mode: 'navigate',
    } as unknown as Request;
    let offlinePromise: Promise<Response> | undefined;
    onFetch?.({
      request: navRequest,
      respondWith(p: Promise<Response>) {
        offlinePromise = p;
      },
    });
    const offlineResponse = await offlinePromise;
    expect(offlineResponse?.status).toBe(503);
    expect(offlineResponse?.headers.get('Cache-Control')).toBe('no-store');
    expect(offlineResponse?.headers.get('Content-Type')).toContain('text/html');
  });
});
