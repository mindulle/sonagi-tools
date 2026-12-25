import type { TextMetrics } from './types';

const BULLET_LINE_PATTERN = /^\s*(?:[-*•·]\s+|\d+[.)]\s+)\S/;

function countSentencesInLine(line: string): number {
  const trimmed = line.trim();
  if (!trimmed) {
    return 0;
  }

  // Mask decimal numbers (e.g. 3.14) and numbered list prefixes (e.g. "1. 항목")
  // so their dots are not miscounted as sentence terminators.
  const sanitized = trimmed
    .replace(/^\d+[.)]\s+/, '')
    .replace(/(?<=\d)\.(?=\d)/g, '_')
    .replace(/(?:e\.g|i\.e|Dr|Mr|Mrs|Ms|Prof|vs|etc|U\.S|U\.K)\./gi, (m) => m.replace(/\./g, '_'));

  const segments = sanitized
    .split(/(?:[.!?。！？]+|…+)(?:\s+|$|(?=["')\]”’」』]))/)
    .map((segment) => segment.replace(/^["'([\s“‘「『]+|["')\]\s”’」』]+$/g, '').trim())
    .filter((segment) => segment.length > 0);

  return segments.length > 0 ? segments.length : 1;
}

export function analyzeText(rawText: string): TextMetrics {
  const normalized = rawText.replace(/\r\n?/g, '\n');

  if (normalized.length === 0) {
    return {
      charsWithSpaces: 0,
      charsWithoutSpaces: 0,
      words: 0,
      sentences: 0,
      bulletItems: 0,
      paragraphs: 0,
    };
  }

  const charsWithSpaces = Array.from(normalized).length;
  const charsWithoutSpaces = Array.from(normalized.replace(/\s+/g, '')).length;

  const trimmed = normalized.trim();
  const words = trimmed ? trimmed.split(/\s+/).length : 0;

  const lines = normalized.split('\n');
  let bulletItems = 0;
  let sentences = 0;

  for (const line of lines) {
    if (BULLET_LINE_PATTERN.test(line)) {
      bulletItems += 1;
    }
    sentences += countSentencesInLine(line);
  }

  const paragraphs = trimmed
    ? trimmed
        .split(/\n\s*\n+/)
        .map((block) => block.trim())
        .filter((block) => block.length > 0).length
    : 0;

  return {
    charsWithSpaces,
    charsWithoutSpaces,
    words,
    sentences,
    bulletItems,
    paragraphs,
  };
}
