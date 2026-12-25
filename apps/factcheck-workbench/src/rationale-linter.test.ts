import { describe, expect, it } from 'vitest';
import { lintRationale } from './rationale-linter';

describe('deterministic English rationale linter', () => {
  it('returns empty results for blank input', () => {
    const result = lintRationale('   \n  ');
    expect(result).toEqual({
      issues: [],
      coverage: {
        conclusion: false,
        instructions: false,
        accuracy: false,
        naturalness: false,
      },
      summary: {
        errorCount: 0,
        warningCount: 0,
        sentenceCount: 0,
      },
    });
  });

  it('passes a clean, well-structured 4-step rationale with zero issues', () => {
    const cleanDraft = [
      'Response A is the safer choice because it follows all prompt constraints and matches official sources.',
      'In the second bullet, Response B violates the negative constraint by mentioning a banned topic.',
      'According to https://www.law.go.kr/lsSc.do?query=test and law.go.kr, the rate is 3.5% (e.g. Article 12), whereas Response B cites an inaccurate figure.',
      'Response A also keeps a consistent polite tone for a user reading an hour-long guide, with natural Korean phrasing.',
    ].join(' ');

    const result = lintRationale(cleanDraft);

    expect(result.issues).toEqual([]);
    expect(result.summary).toEqual({
      errorCount: 0,
      warningCount: 0,
      sentenceCount: 4,
    });
    expect(result.coverage).toEqual({
      conclusion: true,
      instructions: true,
      accuracy: true,
      naturalness: true,
    });
  });

  describe('mechanics rules', () => {
    it('flags lowercase sentence starts while ignoring URLs, parentheticals, and code', () => {
      const flagged = lintRationale('response A is better. however, Response B omits the date.');
      const lowerIssues = flagged.issues.filter((i) => i.id === 'lowercase-sentence-start');
      expect(lowerIssues).toHaveLength(2);
      expect(lowerIssues[0].match).toBe('response');
      expect(lowerIssues[0].sentenceIndex).toBe(1);
      expect(lowerIssues[1].match).toBe('however');
      expect(lowerIssues[1].sentenceIndex).toBe(2);

      const clean = lintRationale(
        'https://www.law.go.kr lists the statute. (see official site) Response A is accurate. `useEffect` is mentioned. e.g. Response A cites the year.'
      );
      expect(clean.issues.filter((i) => i.id === 'lowercase-sentence-start')).toHaveLength(0);
    });

    it('flags missing terminal punctuation at the end of a non-empty paragraph', () => {
      const result = lintRationale(
        'Response A is better.\n\nResponse B omits the closing day without a period'
      );
      const punctIssues = result.issues.filter((i) => i.id === 'missing-terminal-punctuation');
      expect(punctIssues).toHaveLength(1);
      expect(punctIssues[0].sentenceIndex).toBe(2);
      expect(punctIssues[0].severity).toBe('error');
    });

    it('flags repeated consecutive words case-insensitively', () => {
      const result = lintRationale('Response A follows the the rule and is Is accurate.');
      const repeated = result.issues.filter((i) => i.id === 'repeated-word');
      expect(repeated).toHaveLength(2);
      expect(repeated.map((i) => i.match)).toEqual(['the the', 'is Is']);
    });

    it('flags spacing glitches without false positives on URLs, decimals, or abbreviations', () => {
      const flagged = lintRationale(
        'Response A  is accurate ,but Response B is wrong .Response B fails,too.'
      );
      expect(flagged.issues.some((i) => i.id === 'double-space')).toBe(true);
      expect(flagged.issues.filter((i) => i.id === 'space-before-punctuation')).toHaveLength(2);
      expect(flagged.issues.filter((i) => i.id === 'missing-space-after-punctuation')).toHaveLength(
        3
      );

      const clean = lintRationale(
        'According to https://stdict.korean.go.kr/search, the score is 3.5 (e.g. 1,000 won on go.kr and Node.js).'
      );
      expect(clean.issues).toEqual([]);
    });
  });

  describe('grammar rules', () => {
    it('flags incorrect a/an usage and allows phonetic exceptions', () => {
      const errors = lintRationale(
        'Response B has a error, a official link, a inaccurate date, a apology, a extra line, and a unsupported claim. It also mentions an user, an unit, an URL, and an university.'
      );
      const articleIssues = errors.issues.filter((i) => i.id === 'article-a-an');
      expect(articleIssues).toHaveLength(10);
      expect(articleIssues.map((i) => i.match)).toEqual([
        'a error',
        'a official',
        'a inaccurate',
        'a apology',
        'a extra',
        'a unsupported',
        'an user',
        'an unit',
        'an URL',
        'an university',
      ]);

      const clean = lintRationale(
        'Response A is better for a user, a unit, a URL, a university, a one-line summary, and a European city. It takes an hour for an honest review of an API, an official source, and an unsupported claim. Response A omits nothing and Response A and Response B differ.'
      );
      expect(clean.issues.filter((i) => i.id === 'article-a-an')).toHaveLength(0);
    });

    it('flags 3rd-person singular missing -s while allowing valid causative/auxiliary forms', () => {
      const flagged = lintRationale(
        'Response B violate the constraint. It omit the date. This claim contradict the source. This response have errors and Response A do not.'
      );
      const svaIssues = flagged.issues.filter((i) => i.id === 'sva-missing-s');
      expect(svaIssues).toHaveLength(5);
      expect(svaIssues.map((i) => i.match)).toEqual([
        'Response B violate',
        'It omit',
        'This claim contradict',
        'This response have',
        'Response A do not',
      ]);

      const clean = lintRationale(
        'Response A follows the constraint. Awkward phrasing makes it sound unnatural. Does Response A follow the format?'
      );
      expect(clean.issues.filter((i) => i.id === 'sva-missing-s')).toHaveLength(0);
    });

    it('flags be + bare verb mistakes', () => {
      const result = lintRationale(
        'Response B is violate the rule and Both are omit the required detail.'
      );
      const beIssues = result.issues.filter((i) => i.id === 'be-plus-bare-verb');
      expect(beIssues).toHaveLength(2);
      expect(beIssues.map((i) => i.match)).toEqual(['Response B is violate', 'Both are omit']);
    });

    it('flags wrongly pluralized uncountable nouns', () => {
      const result = lintRationale(
        'Response B provides wrong informations, fake evidences, poor advices, and weak feedbacks without knowledges.'
      );
      const uncountable = result.issues.filter((i) => i.id === 'uncountable-plural');
      expect(uncountable).toHaveLength(5);
    });

    it('flags redundant prepositions after transitive verbs', () => {
      const result = lintRationale(
        'Response B mentions about the price, discusses about taxes, explains about rules, and contradicts with the official source.'
      );
      const prepIssues = result.issues.filter((i) => i.id === 'redundant-preposition');
      expect(prepIssues).toHaveLength(4);
    });
  });

  describe('DataAnnotation style and penalty guards', () => {
    it('flags subjective hedging, vague intensifiers, AI clichés, and weak passive voice', () => {
      const draft = [
        'I think Response A is very perfect, and personally I liked it.',
        'In conclusion, it is worth noting that we delve into a comprehensive comparison.',
        'A mistake was made by Response B, and the constraint is violated by Response B.',
      ].join(' ');

      const result = lintRationale(draft);

      expect(result.issues.filter((i) => i.id === 'subjective-hedging')).toHaveLength(3);
      expect(result.issues.filter((i) => i.id === 'vague-intensifier')).toHaveLength(2);
      expect(result.issues.filter((i) => i.id === 'ai-cliche')).toHaveLength(4);
      expect(result.issues.filter((i) => i.id === 'weak-passive')).toHaveLength(2);
      expect(result.summary.warningCount).toBe(11);
      expect(result.summary.errorCount).toBe(0);
    });
  });

  describe('Korean-pitfall deterministic rules', () => {
    it('flags Otherwise used for contrast and accepts In contrast / On the other hand', () => {
      const flagged = lintRationale(
        'Otherwise, Response B omits the closing date. Response A is better.'
      );
      const otherwiseIssues = flagged.issues.filter((i) => i.id === 'misused-otherwise');
      expect(otherwiseIssues).toHaveLength(1);
      expect(otherwiseIssues[0]).toMatchObject({
        category: 'style',
        severity: 'warning',
        match: 'Otherwise,',
        sentenceIndex: 1,
      });

      const clean = lintRationale(
        'In contrast, Response A follows the format. On the other hand, Response B omits the closing date.'
      );
      expect(clean.issues.filter((i) => i.id === 'misused-otherwise')).toHaveLength(0);
    });

    it('flags "except only" and a missing "the" before ordinal conditions', () => {
      const flagged = lintRationale(
        'Response B violates the format except only in the third bullet. Response A follows second condition. Response B misses third constraint.'
      );
      const ordinalIssues = flagged.issues.filter((i) => i.id === 'except-only-ordinal');
      expect(ordinalIssues).toHaveLength(3);
      expect(ordinalIssues.map((i) => i.match)).toEqual([
        'except only',
        'follows second condition',
        'misses third constraint',
      ]);
      expect(ordinalIssues.every((i) => i.category === 'grammar' && i.severity === 'error')).toBe(
        true
      );

      const clean = lintRationale(
        'Response A follows the second condition. Response B violates the format except for the third condition.'
      );
      expect(clean.issues.filter((i) => i.id === 'except-only-ordinal')).toHaveLength(0);
    });

    it('flags number-only condition summaries and leaves concrete descriptions clean', () => {
      const flagged = lintRationale(
        'Response B violates 2 of the 3 conditions. Response A meets 1 condition only.'
      );
      const summaryIssues = flagged.issues.filter((i) => i.id === 'abstract-condition-summary');
      expect(summaryIssues).toHaveLength(2);
      expect(summaryIssues.map((i) => i.match)).toEqual([
        'violates 2 of the 3 conditions',
        'meets 1 condition',
      ]);
      expect(summaryIssues.every((i) => i.category === 'style' && i.severity === 'warning')).toBe(
        true
      );

      const clean = lintRationale(
        'Response B violates the third condition by using a banned word. Response A states an incorrect opening year.'
      );
      expect(clean.issues.filter((i) => i.id === 'abstract-condition-summary')).toHaveLength(0);
    });

    it('flags lowercase response labels but not capitalized labels or URLs', () => {
      const flagged = lintRationale(
        'In contrast, response a omits the date, while response b is accurate.'
      );
      const labelIssues = flagged.issues.filter((i) => i.id === 'lowercase-response-label');
      expect(labelIssues).toHaveLength(2);
      expect(labelIssues.map((i) => i.match)).toEqual(['response a', 'response b']);
      expect(labelIssues.every((i) => i.category === 'mechanics' && i.severity === 'error')).toBe(
        true
      );

      const clean = lintRationale(
        'Response A is accurate. Response B omits the date. See https://x.dev/response a for details.'
      );
      expect(clean.issues.filter((i) => i.id === 'lowercase-response-label')).toHaveLength(0);
    });
  });

  describe('4-step coverage indicators', () => {
    it('detects each coverage step independently', () => {
      const onlyConclusion = lintRationale('Response A is better.');
      expect(onlyConclusion.coverage).toEqual({
        conclusion: true,
        instructions: false,
        accuracy: false,
        naturalness: false,
      });

      const missingResponseInConclusion = lintRationale('This option is better.');
      expect(missingResponseInConclusion.coverage.conclusion).toBe(false);

      const onlyAccuracyAndNaturalness = lintRationale(
        'This claim cannot be verified from official sources and uses an awkward literal translation.'
      );
      expect(onlyAccuracyAndNaturalness.coverage).toEqual({
        conclusion: false,
        instructions: false,
        accuracy: true,
        naturalness: true,
      });
    });
  });
});
