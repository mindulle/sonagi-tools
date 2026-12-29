import { isAuthorizedRequest } from './auth';
import { isConfirmationEmail, parseIncomingEmail } from './email-parser';
import type {
  Env,
  IncomingEmailMessage,
  KvStore,
  NewsInboxIndexEntry,
  NewsInboxItem,
  WorkerExecutionContext,
} from './types';

export const SERVICE_NAME = 'sonagi-news-inbox';
export const ITEM_TTL_SECONDS = 2_592_000; // 30 days
export const INDEX_KEY = 'index';
export const MAX_INDEX_ITEMS = 200;
export const DEFAULT_ITEMS_LIMIT = 30;
export const DEFAULT_FORWARD_TO = 'sonagi.dev@gmail.com';

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'no-store',
    },
  });
}

async function loadIndex(kv: KvStore): Promise<NewsInboxIndexEntry[]> {
  try {
    const raw = await kv.get<unknown>(INDEX_KEY, 'json');
    if (Array.isArray(raw)) {
      return raw as NewsInboxIndexEntry[];
    }
    return [];
  } catch (err) {
    console.error('Failed to read NEWS_INBOX index from KV', {
      error: err instanceof Error ? err.message : String(err),
    });
    return [];
  }
}

function parseLimitParam(rawLimit: string | null): number {
  if (!rawLimit) {
    return DEFAULT_ITEMS_LIMIT;
  }
  const parsed = Number.parseInt(rawLimit, 10);
  if (!Number.isFinite(parsed) || parsed <= 0) {
    return DEFAULT_ITEMS_LIMIT;
  }
  return Math.min(parsed, MAX_INDEX_ITEMS);
}

const worker = {
  async email(
    message: IncomingEmailMessage,
    env: Env,
    _ctx: WorkerExecutionContext
  ): Promise<void> {
    const raw = await new Response(message.raw).arrayBuffer();
    const item = await parseIncomingEmail(raw, {
      from: message.from,
      to: message.to,
      headerSubject: message.headers.get('subject'),
    });

    await env.NEWS_INBOX.put(`item:${item.id}`, JSON.stringify(item), {
      expirationTtl: ITEM_TTL_SECONDS,
    });

    const entry: NewsInboxIndexEntry = {
      id: item.id,
      receivedAt: item.receivedAt,
      to: item.to,
      from: item.from,
      subject: item.subject,
      snippet: item.snippet,
    };

    const existingIndex = await loadIndex(env.NEWS_INBOX);
    const nextIndex = [
      entry,
      ...existingIndex.filter((existing) => existing.id !== entry.id),
    ].slice(0, MAX_INDEX_ITEMS);
    await env.NEWS_INBOX.put(INDEX_KEY, JSON.stringify(nextIndex));

    if (isConfirmationEmail(item.subject, item.text)) {
      const forwardTo = env.FORWARD_TO || DEFAULT_FORWARD_TO;
      try {
        await message.forward(forwardTo);
      } catch (err) {
        console.error('Failed to auto-forward confirmation email', {
          id: item.id,
          to: item.to,
          forwardTo,
          error: err instanceof Error ? err.message : String(err),
        });
      }
    }
  },

  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return jsonResponse({ error: 'Method not allowed' }, 405);
    }

    const url = new URL(request.url);
    const { pathname } = url;

    if (pathname === '/health') {
      return jsonResponse({ ok: true, service: SERVICE_NAME }, 200);
    }

    if (pathname === '/api/items') {
      if (!(await isAuthorizedRequest(request, env.NEWS_INBOX_TOKEN))) {
        return jsonResponse({ error: 'Unauthorized' }, 401);
      }

      const limit = parseLimitParam(url.searchParams.get('limit'));
      const sinceParam = url.searchParams.get('since');
      let sinceMs: number | null = null;

      if (sinceParam !== null && sinceParam.trim() !== '') {
        const parsedSince = Date.parse(sinceParam);
        if (Number.isNaN(parsedSince)) {
          return jsonResponse({ error: 'Invalid since timestamp' }, 400);
        }
        sinceMs = parsedSince;
      }

      const index = await loadIndex(env.NEWS_INBOX);
      const filtered =
        sinceMs === null
          ? index
          : index.filter((entry) => {
              const entryMs = Date.parse(entry.receivedAt);
              return !Number.isNaN(entryMs) && entryMs >= sinceMs;
            });

      return jsonResponse(filtered.slice(0, limit), 200);
    }

    if (pathname.startsWith('/api/items/')) {
      if (!(await isAuthorizedRequest(request, env.NEWS_INBOX_TOKEN))) {
        return jsonResponse({ error: 'Unauthorized' }, 401);
      }

      const rawId = pathname.slice('/api/items/'.length);
      if (!rawId || rawId.includes('/')) {
        return jsonResponse({ error: 'Not found' }, 404);
      }

      let id: string;
      try {
        id = decodeURIComponent(rawId);
      } catch {
        return jsonResponse({ error: 'Invalid item id' }, 400);
      }

      const item = await env.NEWS_INBOX.get<NewsInboxItem>(`item:${id}`, 'json');
      if (!item) {
        return jsonResponse({ error: 'Not found' }, 404);
      }

      return jsonResponse(item, 200);
    }

    return jsonResponse({ error: 'Not found' }, 404);
  },
};

export default worker;
