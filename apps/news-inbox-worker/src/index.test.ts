import { describe, expect, it, vi } from 'vitest';
import { isConfirmationEmail, MAX_LINKS, MAX_TEXT_BYTES, stripHtml } from './email-parser';
import worker, {
  DEFAULT_FORWARD_TO,
  INDEX_KEY,
  ITEM_TTL_SECONDS,
  MAX_INDEX_ITEMS,
  SERVICE_NAME,
} from './index';
import type {
  Env,
  IncomingEmailMessage,
  KvPutOptions,
  KvStore,
  NewsInboxIndexEntry,
  NewsInboxItem,
  WorkerExecutionContext,
} from './types';

class MemoryKv implements KvStore {
  public readonly store = new Map<string, { value: string; options?: KvPutOptions }>();

  get(key: string, type?: 'text'): Promise<string | null>;
  get<T>(key: string, type: 'json'): Promise<T | null>;
  get(key: string, type: 'text' | 'json' = 'text'): Promise<unknown> {
    const entry = this.store.get(key);
    if (!entry) {
      return Promise.resolve(null);
    }
    if (type === 'json') {
      return Promise.resolve(JSON.parse(entry.value) as unknown);
    }
    return Promise.resolve(entry.value);
  }

  put(key: string, value: string, options?: KvPutOptions): Promise<void> {
    this.store.set(key, { value, options });
    return Promise.resolve();
  }
}

function makeRawStream(rawMime: string): ReadableStream<Uint8Array> {
  const bytes = new TextEncoder().encode(rawMime);
  return new ReadableStream<Uint8Array>({
    start(controller) {
      controller.enqueue(bytes);
      controller.close();
    },
  });
}

function makeEmailMessage(options: {
  from?: string;
  to?: string;
  subject?: string;
  rawMime: string;
  forwardImpl?: (rcptTo: string) => Promise<void>;
}): { message: IncomingEmailMessage; forward: ReturnType<typeof vi.fn> } {
  const forward = vi.fn(options.forwardImpl ?? (() => Promise.resolve()));
  const headers = new Headers();
  if (options.subject) {
    headers.set('subject', options.subject);
  }
  const message: IncomingEmailMessage = {
    from: options.from ?? 'sender@example.com',
    to: options.to ?? 'news@sonagi.space',
    headers,
    raw: makeRawStream(options.rawMime),
    forward,
  };
  return { message, forward };
}

function makeCtx(): WorkerExecutionContext {
  return {
    waitUntil: vi.fn(),
    passThroughOnException: vi.fn(),
  };
}

describe('news-inbox-worker', () => {
  describe('MIME parsing (text + HTML fallback)', () => {
    it('parses plain text email, caps text at 16KB and links at 15 clean http(s) URLs', async () => {
      const kv = new MemoryKv();
      const env: Env = { NEWS_INBOX: kv, NEWS_INBOX_TOKEN: 'secret-token' };

      const urls = Array.from({ length: 20 }, (_, idx) => `https://example.com/article-${idx + 1}`);
      const longBody = [
        'Weekly AI Digest',
        ...urls,
        'Duplicate link: https://example.com/article-1.',
        'Ignored: mailto:test@example.com javascript:alert(1)',
        'A'.repeat(20_000),
      ].join('\n');

      const rawMime = [
        'From: TLDR Newsletter <dan@tldrnewsletter.com>',
        'To: news@sonagi.space',
        'Subject: Weekly AI Digest #42',
        'Content-Type: text/plain; charset="utf-8"',
        '',
        longBody,
      ].join('\r\n');

      const { message, forward } = makeEmailMessage({
        from: 'bounces+123@tldrnewsletter.com',
        to: 'news@sonagi.space',
        subject: 'Weekly AI Digest #42',
        rawMime,
      });

      await worker.email(message, env, makeCtx());

      expect(forward).not.toHaveBeenCalled();

      const index = await kv.get<NewsInboxIndexEntry[]>(INDEX_KEY, 'json');
      expect(index).toHaveLength(1);
      const entry = index![0];
      expect(entry.to).toBe('news@sonagi.space');
      expect(entry.from).toBe('TLDR Newsletter <dan@tldrnewsletter.com>');
      expect(entry.subject).toBe('Weekly AI Digest #42');
      expect(entry.snippet).toContain('Weekly AI Digest');

      const storedRaw = kv.store.get(`item:${entry.id}`);
      expect(storedRaw?.options?.expirationTtl).toBe(ITEM_TTL_SECONDS);

      const fullItem = JSON.parse(storedRaw!.value) as NewsInboxItem;
      expect(new TextEncoder().encode(fullItem.text).byteLength).toBeLessThanOrEqual(
        MAX_TEXT_BYTES
      );
      expect(fullItem.links).toHaveLength(MAX_LINKS);
      expect(fullItem.links[0]).toBe('https://example.com/article-1');
      expect(fullItem.links.every((u) => u.startsWith('http://') || u.startsWith('https://'))).toBe(
        true
      );
    });

    it('falls back to cleanly stripped HTML when text/plain part is missing', async () => {
      const kv = new MemoryKv();
      const env: Env = { NEWS_INBOX: kv };

      const htmlBody = [
        '<html><head><style>body { color: red; }</style><script>alert(1)</script></head>',
        '<body>',
        '<h1>Design &amp; Engineering</h1>',
        '<p>Read the <a href="https://sonagi.space/post?a=1&amp;b=2">full story</a> today!</p>',
        '<p><a href="mailto:hello@sonagi.space">Email us</a></p>',
        '</body></html>',
      ].join('');

      const rawMime = [
        'From: Design Digest <digest@example.com>',
        'To: news@sonagi.space',
        'Subject: HTML Only Issue',
        'Content-Type: text/html; charset="utf-8"',
        '',
        htmlBody,
      ].join('\r\n');

      const { message } = makeEmailMessage({ rawMime });
      await worker.email(message, env, makeCtx());

      const index = await kv.get<NewsInboxIndexEntry[]>(INDEX_KEY, 'json');
      const fullItem = await kv.get<NewsInboxItem>(`item:${index![0].id}`, 'json');

      expect(fullItem?.text).toContain('Design & Engineering');
      expect(fullItem?.text).toContain('Read the full story today!');
      expect(fullItem?.text).not.toContain('color: red');
      expect(fullItem?.text).not.toContain('alert(1)');
      expect(fullItem?.links).toEqual(['https://sonagi.space/post?a=1&b=2']);
    });

    it('stripHtml decodes entities and removes comments and noise tags', () => {
      const cleaned = stripHtml(
        '<!-- comment --><style>.x{}</style><p>Hello&nbsp;&#39;World&#39; &amp; &#x2605;</p>'
      );
      expect(cleaned).toBe("Hello 'World' & ★");
    });
  });

  describe('confirmation email detection & safety auto-forward', () => {
    it('detects English and Korean confirmation keywords case-insensitively', () => {
      expect(isConfirmationEmail('Please Confirm your email', 'Click below')).toBe(true);
      expect(isConfirmationEmail('Welcome', 'Verify your address here')).toBe(true);
      expect(isConfirmationEmail('Activate your account', 'Thanks')).toBe(true);
      expect(isConfirmationEmail('Manage subscription', 'Hello')).toBe(true);
      expect(isConfirmationEmail('이메일 인증 안내', '링크를 눌러주세요')).toBe(true);
      expect(isConfirmationEmail('뉴스레터', '구독 확인을 완료하세요')).toBe(true);
      expect(isConfirmationEmail('안내', '주소를 확인해 주세요')).toBe(true);
      expect(isConfirmationEmail('Weekly Tech Roundup', 'Top 5 stories this week')).toBe(false);
    });

    it('auto-forwards confirmation emails to verified destination', async () => {
      const kv = new MemoryKv();
      const env: Env = { NEWS_INBOX: kv };

      const rawMime = [
        'From: newsletter@substack.com',
        'To: news@sonagi.space',
        'Subject: Please confirm your subscription',
        'Content-Type: text/plain; charset="utf-8"',
        '',
        'Click https://substack.com/confirm?token=abc to complete signup.',
      ].join('\r\n');

      const { message, forward } = makeEmailMessage({ rawMime });
      await worker.email(message, env, makeCtx());

      expect(forward).toHaveBeenCalledTimes(1);
      expect(forward).toHaveBeenCalledWith(DEFAULT_FORWARD_TO);

      const index = await kv.get<NewsInboxIndexEntry[]>(INDEX_KEY, 'json');
      expect(index).toHaveLength(1);
    });

    it('still stores item in KV when message.forward throws', async () => {
      const kv = new MemoryKv();
      const env: Env = { NEWS_INBOX: kv };
      const consoleErrorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);

      const rawMime = [
        'From: auth@example.kr',
        'To: news@sonagi.space',
        'Subject: 구독 확인 요청',
        'Content-Type: text/plain; charset="utf-8"',
        '',
        '인증 링크를 클릭해 주세요.',
      ].join('\r\n');

      const { message, forward } = makeEmailMessage({
        rawMime,
        forwardImpl: () => Promise.reject(new Error('Forward destination temporarily unavailable')),
      });

      await expect(worker.email(message, env, makeCtx())).resolves.toBeUndefined();

      expect(forward).toHaveBeenCalledTimes(1);
      expect(consoleErrorSpy).toHaveBeenCalled();

      const index = await kv.get<NewsInboxIndexEntry[]>(INDEX_KEY, 'json');
      expect(index).toHaveLength(1);
      const storedItem = await kv.get<NewsInboxItem>(`item:${index![0].id}`, 'json');
      expect(storedItem?.subject).toBe('구독 확인 요청');

      consoleErrorSpy.mockRestore();
    });
  });

  describe('KV storage & rolling index cap', () => {
    it('caps index at 200 items with newest item first', async () => {
      const kv = new MemoryKv();
      const env: Env = { NEWS_INBOX: kv };

      const existing: NewsInboxIndexEntry[] = Array.from({ length: MAX_INDEX_ITEMS }, (_, idx) => ({
        id: `old-${idx}`,
        receivedAt: new Date(Date.UTC(2026, 0, 1, 0, idx)).toISOString(),
        to: 'news@sonagi.space',
        from: 'old@example.com',
        subject: `Old #${idx}`,
        snippet: `Old snippet ${idx}`,
      }));
      await kv.put(INDEX_KEY, JSON.stringify(existing));

      const rawMime = [
        'From: fresh@example.com',
        'To: news@sonagi.space',
        'Subject: Brand New Issue',
        'Content-Type: text/plain; charset="utf-8"',
        '',
        'Hello from the newest newsletter.',
      ].join('\r\n');

      const { message } = makeEmailMessage({ rawMime });
      await worker.email(message, env, makeCtx());

      const updatedIndex = await kv.get<NewsInboxIndexEntry[]>(INDEX_KEY, 'json');
      expect(updatedIndex).toHaveLength(MAX_INDEX_ITEMS);
      expect(updatedIndex![0].subject).toBe('Brand New Issue');
      expect(updatedIndex![MAX_INDEX_ITEMS - 1].id).toBe(`old-${MAX_INDEX_ITEMS - 2}`);
      expect(updatedIndex!.some((e) => e.id === `old-${MAX_INDEX_ITEMS - 1}`)).toBe(false);
    });
  });

  describe('HTTP read-only API & auth fail-closed', () => {
    it('serves GET /health without auth', async () => {
      const kv = new MemoryKv();
      const res = await worker.fetch(new Request('https://worker.example/health'), {
        NEWS_INBOX: kv,
      });

      expect(res.status).toBe(200);
      expect(await res.json()).toEqual({ ok: true, service: SERVICE_NAME });
    });

    it('fails closed with 401 when token is unset, missing, or invalid', async () => {
      const kv = new MemoryKv();

      // Unset secret -> fail closed even if caller sends a header
      const unsetRes = await worker.fetch(
        new Request('https://worker.example/api/items', {
          headers: { Authorization: 'Bearer anything' },
        }),
        { NEWS_INBOX: kv }
      );
      expect(unsetRes.status).toBe(401);

      const env: Env = { NEWS_INBOX: kv, NEWS_INBOX_TOKEN: 'expected-secret-token' };

      // Missing Authorization header
      const missingRes = await worker.fetch(new Request('https://worker.example/api/items'), env);
      expect(missingRes.status).toBe(401);

      // Invalid token
      const wrongRes = await worker.fetch(
        new Request('https://worker.example/api/items', {
          headers: { Authorization: 'Bearer wrong-token' },
        }),
        env
      );
      expect(wrongRes.status).toBe(401);

      // Item detail endpoint also fails closed
      const itemUnauthRes = await worker.fetch(
        new Request('https://worker.example/api/items/some-id'),
        env
      );
      expect(itemUnauthRes.status).toBe(401);
    });

    it('returns filtered JSON array for GET /api/items and item JSON for GET /api/items/:id', async () => {
      const kv = new MemoryKv();
      const env: Env = { NEWS_INBOX: kv, NEWS_INBOX_TOKEN: 'valid-token-123' };

      const entries: NewsInboxIndexEntry[] = [
        {
          id: 'item-3',
          receivedAt: '2026-12-29T06:00:00.000Z',
          to: 'news@sonagi.space',
          from: 'c@example.com',
          subject: 'Third',
          snippet: 'Third snippet',
        },
        {
          id: 'item-2',
          receivedAt: '2026-12-28T12:00:00.000Z',
          to: 'news@sonagi.space',
          from: 'b@example.com',
          subject: 'Second',
          snippet: 'Second snippet',
        },
        {
          id: 'item-1',
          receivedAt: '2026-12-27T08:00:00.000Z',
          to: 'news@sonagi.space',
          from: 'a@example.com',
          subject: 'First',
          snippet: 'First snippet',
        },
      ];
      await kv.put(INDEX_KEY, JSON.stringify(entries));
      await kv.put(
        'item:item-2',
        JSON.stringify({
          ...entries[1],
          text: 'Full body of second issue',
          links: ['https://example.com/2'],
        } satisfies NewsInboxItem)
      );

      const authHeaders = { Authorization: 'Bearer valid-token-123' };

      // List with limit & since
      const listRes = await worker.fetch(
        new Request('https://worker.example/api/items?limit=1&since=2026-12-28T00:00:00.000Z', {
          headers: authHeaders,
        }),
        env
      );
      expect(listRes.status).toBe(200);
      const listData = (await listRes.json()) as NewsInboxIndexEntry[];
      expect(Array.isArray(listData)).toBe(true);
      expect(listData).toHaveLength(1);
      expect(listData[0].id).toBe('item-3');

      // Invalid since -> 400
      const badSinceRes = await worker.fetch(
        new Request('https://worker.example/api/items?since=not-a-date', {
          headers: authHeaders,
        }),
        env
      );
      expect(badSinceRes.status).toBe(400);

      // Item detail -> 200
      const detailRes = await worker.fetch(
        new Request('https://worker.example/api/items/item-2', {
          headers: authHeaders,
        }),
        env
      );
      expect(detailRes.status).toBe(200);
      const detail = (await detailRes.json()) as NewsInboxItem;
      expect(detail.text).toBe('Full body of second issue');
      expect(detail.links).toEqual(['https://example.com/2']);

      // Missing item -> 404
      const missingItemRes = await worker.fetch(
        new Request('https://worker.example/api/items/does-not-exist', {
          headers: authHeaders,
        }),
        env
      );
      expect(missingItemRes.status).toBe(404);

      // Non-GET -> 405
      const postRes = await worker.fetch(
        new Request('https://worker.example/api/items', {
          method: 'POST',
          headers: authHeaders,
        }),
        env
      );
      expect(postRes.status).toBe(405);
    });
  });
});
