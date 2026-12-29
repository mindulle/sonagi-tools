# sonagi-news-inbox

Lightweight Cloudflare Email Worker (`sonagi-news-inbox`) that ingests newsletters sent to `news@sonagi.space` (and any additional domain routed to this worker) into Cloudflare KV (`NEWS_INBOX`), exposing a read-only Bearer-authenticated JSON API.

## Features

- **MIME ingestion (`email()`)**: Buffers `message.raw` once, parses via `postal-mime`, strips HTML cleanly when plain text is absent, caps `text` at 16KB UTF-8, and extracts up to 15 clean `http(s)` links.
- **KV storage**: Stores each full item at `item:<id>` with a 30-day TTL (`2592000` seconds) and maintains a rolling `index` key containing metadata for the latest 200 items.
- **Safety auto-forward**: Automatically forwards emails containing confirmation/verification keywords (`confirm`, `verify`, `activate`, `subscription`, `인증`, `구독 확인`, `확인해`) to `sonagi.dev@gmail.com` inside a `try/catch` so KV storage always succeeds.
- **Read-only HTTP API (`fetch()`)**:
  - `GET /health` -> `{ "ok": true, "service": "sonagi-news-inbox" }`
  - `GET /api/items?limit=30&since=<iso>` -> JSON array of recent index entries (requires `Authorization: Bearer <NEWS_INBOX_TOKEN>`, constant-time comparison, fail-closed `401`)
  - `GET /api/items/<id>` -> Full stored item JSON (requires Bearer auth)

## Deploy & Routing

```bash
cd apps/news-inbox-worker
wrangler secret put NEWS_INBOX_TOKEN
wrangler deploy
```

To route another domain (e.g., `news@new-domain.com`) to this same worker:

```bash
wrangler email routing rules create <new-domain> \
  --name "Route news@<new-domain> to sonagi-news-inbox" \
  --match-type literal \
  --match-field to \
  --match-value "news@<new-domain>" \
  --action-type worker \
  --action-value sonagi-news-inbox
```
