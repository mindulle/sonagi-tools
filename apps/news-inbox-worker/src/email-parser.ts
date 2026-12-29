import PostalMime from 'postal-mime';
import type { NewsInboxItem } from './types';

export const MAX_TEXT_BYTES = 16 * 1024;
export const MAX_SNIPPET_CHARS = 240;
export const MAX_LINKS = 15;

export const CONFIRMATION_KEYWORDS = [
  'confirm',
  'verify',
  'activate',
  'subscription',
  '인증',
  '구독 확인',
  '확인해',
] as const;

const NAMED_HTML_ENTITIES: Record<string, string> = {
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
  nbsp: ' ',
  ndash: '-',
  mdash: '-',
  hellip: '...',
};

const utf8Encoder = new TextEncoder();

export function truncateUtf8(input: string, maxBytes: number): string {
  if (maxBytes <= 0 || input.length === 0) {
    return '';
  }

  if (utf8Encoder.encode(input).byteLength <= maxBytes) {
    return input;
  }

  let usedBytes = 0;
  let result = '';
  for (const char of input) {
    const charBytes = utf8Encoder.encode(char).byteLength;
    if (usedBytes + charBytes > maxBytes) {
      break;
    }
    result += char;
    usedBytes += charBytes;
  }
  return result;
}

export function decodeHtmlEntities(input: string): string {
  return input.replace(/&(#x[0-9a-fA-F]+|#\d+|[a-zA-Z]+);/g, (match, entity: string) => {
    if (entity.startsWith('#x') || entity.startsWith('#X')) {
      const codePoint = Number.parseInt(entity.slice(2), 16);
      if (Number.isInteger(codePoint) && codePoint >= 0 && codePoint <= 0x10ffff) {
        return String.fromCodePoint(codePoint);
      }
      return match;
    }

    if (entity.startsWith('#')) {
      const codePoint = Number.parseInt(entity.slice(1), 10);
      if (Number.isInteger(codePoint) && codePoint >= 0 && codePoint <= 0x10ffff) {
        return String.fromCodePoint(codePoint);
      }
      return match;
    }

    const mapped = NAMED_HTML_ENTITIES[entity.toLowerCase()];
    return mapped ?? match;
  });
}

export function stripHtml(html: string): string {
  const withoutNoise = html
    .replace(/<!--[\s\S]*?-->/g, ' ')
    .replace(/<(head|script|style|noscript)\b[^>]*>[\s\S]*?<\/\1>/gi, ' ');

  const withBreaks = withoutNoise
    .replace(/<br\s*\/?>/gi, '\n')
    .replace(/<\/(p|div|li|tr|h[1-6]|section|article|header|footer|blockquote|table)>/gi, '\n')
    .replace(/<\/?(td|th)\b[^>]*>/gi, ' ')
    .replace(/<[^>]+>/g, '');

  const decoded = decodeHtmlEntities(withBreaks);

  return decoded
    .replace(/\r\n?/g, '\n')
    .split('\n')
    .map((line) => line.replace(/[ \t\f\v]+/g, ' ').trim())
    .join('\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

export function buildSnippet(text: string, maxChars = MAX_SNIPPET_CHARS): string {
  const collapsed = text.replace(/\s+/g, ' ').trim();
  const chars = Array.from(collapsed);
  if (chars.length <= maxChars) {
    return collapsed;
  }
  return `${chars
    .slice(0, Math.max(1, maxChars - 1))
    .join('')
    .trimEnd()}…`;
}

function cleanUrl(rawUrl: string): string | null {
  const decoded = decodeHtmlEntities(rawUrl).trim();
  const trimmed = decoded.replace(/[.,;:!?'"<>)\]]+$/, '');
  if (!trimmed) {
    return null;
  }

  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return null;
    }
    return parsed.toString();
  } catch {
    return null;
  }
}

export function extractLinks(
  text: string | undefined,
  html: string | undefined,
  maxLinks = MAX_LINKS
): string[] {
  const unique = new Set<string>();

  const addCandidate = (candidate: string | undefined) => {
    if (!candidate || unique.size >= maxLinks) {
      return;
    }
    const cleaned = cleanUrl(candidate);
    if (cleaned) {
      unique.add(cleaned);
    }
  };

  if (html) {
    const anchorHrefRegex = /<a\b[^>]*?\bhref\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s"'=<>`]+))/gi;
    let match: RegExpExecArray | null = anchorHrefRegex.exec(html);
    while (match && unique.size < maxLinks) {
      addCandidate(match[1] ?? match[2] ?? match[3]);
      match = anchorHrefRegex.exec(html);
    }
  }

  if (text && unique.size < maxLinks) {
    const bareUrlRegex = /https?:\/\/[^\s"'<>]+/gi;
    let match: RegExpExecArray | null = bareUrlRegex.exec(text);
    while (match && unique.size < maxLinks) {
      addCandidate(match[0]);
      match = bareUrlRegex.exec(text);
    }
  }

  if (!text && html && unique.size < maxLinks) {
    const stripped = stripHtml(html);
    const bareUrlRegex = /https?:\/\/[^\s"'<>]+/gi;
    let match: RegExpExecArray | null = bareUrlRegex.exec(stripped);
    while (match && unique.size < maxLinks) {
      addCandidate(match[0]);
      match = bareUrlRegex.exec(stripped);
    }
  }

  return Array.from(unique);
}

export function isConfirmationEmail(subject: string, text: string): boolean {
  const haystack = `${subject}\n${text}`.toLowerCase();
  return CONFIRMATION_KEYWORDS.some((keyword) => haystack.includes(keyword));
}

function formatSender(
  parsedFrom: { address?: string; name?: string } | undefined,
  envelopeFrom: string
): string {
  const address = parsedFrom?.address?.trim();
  if (!address) {
    return envelopeFrom;
  }
  const name = parsedFrom?.name?.trim();
  return name ? `${name} <${address}>` : address;
}

export interface EmailEnvelopeInfo {
  from: string;
  to: string;
  headerSubject?: string | null;
}

export async function parseIncomingEmail(
  raw: ArrayBuffer,
  envelope: EmailEnvelopeInfo,
  now: Date = new Date()
): Promise<NewsInboxItem> {
  const parsed = await PostalMime.parse(raw);

  const subject = parsed.subject?.trim() || envelope.headerSubject?.trim() || '(no subject)';
  const rawText = parsed.text?.trim()
    ? parsed.text.replace(/\r\n?/g, '\n').trim()
    : parsed.html
      ? stripHtml(parsed.html)
      : '';

  const text = truncateUtf8(rawText, MAX_TEXT_BYTES);
  const snippet = buildSnippet(text);
  const links = extractLinks(parsed.text, parsed.html, MAX_LINKS);

  return {
    id: crypto.randomUUID(),
    receivedAt: now.toISOString(),
    to: envelope.to,
    from: formatSender(parsed.from, envelope.from),
    subject,
    snippet,
    text,
    links,
  };
}
