import { describe, expect, it } from 'vitest';
import { analyzeText } from './text-metrics';

describe('deterministic text metrics counter', () => {
  it('returns zeros for empty text', () => {
    expect(analyzeText('')).toEqual({
      charsWithSpaces: 0,
      charsWithoutSpaces: 0,
      words: 0,
      sentences: 0,
      bulletItems: 0,
      paragraphs: 0,
    });
  });

  it('counts Korean and English sentences without splitting decimals or abbreviations', () => {
    const sample = '원주율은 약 3.14입니다. 정말 정확할까요? Dr. Kim explained it (e.g. Pi).';
    const metrics = analyzeText(sample);

    expect(metrics.sentences).toBe(3);
    expect(metrics.paragraphs).toBe(1);
    expect(metrics.words).toBe(11);
    expect(metrics.charsWithSpaces).toBe(sample.length);
    expect(metrics.charsWithoutSpaces).toBe(sample.replace(/\s+/g, '').length);
  });

  it('counts bullet items and paragraphs accurately across CRLF line endings', () => {
    const sample = [
      '첫 번째 문단입니다.',
      '',
      '- 첫 번째 불릿',
      '* 두 번째 불릿',
      '1. 세 번째 번호 항목',
      '2) 네 번째 번호 항목',
    ].join('\r\n');

    const metrics = analyzeText(sample);
    expect(metrics.bulletItems).toBe(4);
    expect(metrics.paragraphs).toBe(2);
    expect(metrics.sentences).toBe(5);
  });
});
