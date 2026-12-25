import type { RationaleCoverage, RationaleIssue, RationaleLintResult } from './types';

export type {
  RationaleCoverage,
  RationaleIssue,
  RationaleIssueCategory,
  RationaleIssueSeverity,
  RationaleLintResult,
  RationaleLintSummary,
} from './types';

const URL_PATTERN = /\b(?:https?:\/\/|www\.)[^\s<>"'`]+?(?=[.,;:!?)\]]*(?:\s|$))/gi;

const DOMAIN_PATTERN =
  /\b[a-z0-9-]+(?:\.(?:go|or|co|ac|re|pe)\.kr|\.(?:com|org|net|edu|gov|io|kr|jp|uk|us|dev|app|ai))\b/gi;

const FILENAME_EXT_PATTERN =
  /\b[a-z0-9_-]+\.(?:js|ts|tsx|jsx|py|md|json|css|html|xml|yml|yaml|sql)\b/gi;

const ABBREVIATION_PATTERN =
  /\b(?:e\.g|i\.e|etc|vs|Dr|Mr|Mrs|Ms|Prof|U\.S|U\.K|No|Fig|St|Jan|Feb|Mar|Apr|Aug|Sept|Oct|Nov|Dec)\./gi;

const VOWEL_SOUND_ACRONYMS = new Set([
  'AI',
  'API',
  'FAQ',
  'HR',
  'HTML',
  'HTTP',
  'HTTPS',
  'ID',
  'IP',
  'ISP',
  'IT',
  'LLM',
  'MBA',
  'NGO',
  'OS',
  'SEO',
  'SQL',
  'SSN',
  'XML',
]);

const CONSONANT_SOUND_ACRONYMS = new Set([
  'EU',
  'UI',
  'UK',
  'UN',
  'URI',
  'URL',
  'US',
  'UTF',
  'UUID',
  'UX',
]);

const SILENT_H_PATTERN = /^(?:hour|honest|honor|honour|heir|herb)/i;

const CONSONANT_U_O_EU_PATTERN =
  /^(?:user|use[a-z]*|usag|usur|unit[a-z]*|univ[a-z]*|uniq[a-z]*|unif[a-z]*|unil[a-z]*|union|uran|urin|util[a-z]*|utop|eul|eup|eur|one(?:-|$)|once)/i;

const LABEL_PRECEDER_PATTERN =
  /\b(?:response|model|option|answer|part|section|bullet|item|grade|type|plan|choice|draft)\s*$/i;

const NON_ARTICLE_FOLLOWERS = new Set([
  'and',
  'or',
  'is',
  'are',
  'was',
  'were',
  'has',
  'have',
  'had',
  'does',
  'do',
  'did',
  'can',
  'could',
  'will',
  'would',
  'should',
  'may',
  'might',
  'must',
  'also',
  'only',
  'still',
  'in',
  'on',
  'of',
  'at',
  'to',
  'for',
  'as',
  'if',
  'about',
  'after',
  'before',
  'into',
  'over',
  'under',
  'until',
  'upon',
  'violates',
  'follows',
  'omits',
  'includes',
  'states',
  'claims',
  'provides',
  'gives',
  'uses',
  'adds',
  'breaks',
  'fails',
  'misses',
  'sounds',
  'reads',
  'contradicts',
  'fabricates',
  'ignores',
  'mentions',
]);

const SVA_EXEMPT_PRECEDER_PATTERN =
  /\b(?:does|did|can|could|will|would|should|shall|may|might|must|make|makes|made|making|let|lets|letting|help|helps|helped|helping|see|sees|saw|hear|hears|heard)\s*$/i;

const SVA_MISSING_S_PATTERN =
  /\b(Response\s+[AB]|It|This\s+(?:claim|response))\s+(follow|violate|break|state|claim|mention|omit|include|ignore|give|use|add|change|read|sound|contradict|fabricate|miss|mix|have|do\s+not)\b/gi;

const BE_PLUS_BARE_VERB_PATTERN =
  /\b(Response\s+[AB]|It|This|Both)\s+(is|are)\s+(violate|follow|mention|omit|break|ignore|use|add|include|state|claim|contradict)\b/gi;

const UNCOUNTABLE_PLURAL_PATTERN = /\b(informations|evidences|advices|feedbacks|knowledges)\b/gi;

const REDUNDANT_PREPOSITION_PATTERN =
  /\b(mention(?:s|ed|ing)?\s+about|discuss(?:es|ed|ing)?\s+about|explain(?:s|ed|ing)?\s+about|contradict(?:s|ed|ing)?\s+with)\b/gi;

const REPEATED_WORD_PATTERN = /\b([A-Za-z]+)\s+\1\b/gi;

const ARTICLE_A_AN_PATTERN = /\b(a|an)\s+([A-Za-z][A-Za-z-]*)\b/gi;

const SUBJECTIVE_HEDGING_PATTERN =
  /\b(I\s+think|I\s+feel|I\s+believe|I\s+liked|It\s+seems\s+like|in\s+my\s+opinion|personally)\b/gi;

const VAGUE_INTENSIFIER_PATTERN =
  /\b(perfect|awesome|amazing|totally|really|very|obviously|definitely)\b/gi;

const AI_CLICHE_PATTERN =
  /\b(In\s+conclusion|It\s+is\s+important\s+to\s+note|It\s+is\s+worth\s+noting|delve\s+into|comprehensive|overall,\s+both\s+responses)\b/gi;

const WEAK_PASSIVE_PATTERN =
  /\b(was\s+made\s+by|is\s+violated\s+by|was\s+omitted\s+by|was\s+broken\s+by)\b/gi;

const MISUSED_OTHERWISE_PATTERN = /^(?:[-*•·]\s+|\d+[.)]\s+)?otherwise,/i;

const EXCEPT_ONLY_ORDINAL_PATTERN =
  /\bexcept\s+only\b|\b(?:except|follows|meets|misses|violates)\s+(?:for\s+)?(?:1st|2nd|3rd|\d+th|first|second|third|fourth)\s+(?:condition|constraint|bullet|sentence)\b/gi;

const ABSTRACT_CONDITION_SUMMARY_PATTERN =
  /\b(?:matches|meets|follows|breaks|violates)\s+\d+\s+(?:of\s+(?:all\s+of\s+)?)?(?:the\s+)?\d*\s*conditions?\b/gi;

const LOWERCASE_RESPONSE_LABEL_PATTERN = /\bresponse\s+[ab]\b/g;

const COVERAGE_RESPONSE_PATTERN = /\bresponse\s+[ab]\b/i;
const COVERAGE_CONCLUSION_TERM_PATTERN =
  /\b(?:better|safer|stronger|more\s+accurate|preferred|choice)\b/i;
const COVERAGE_INSTRUCTIONS_PATTERN =
  /\b(?:constraint|constraints|condition|conditions|requirement|requirements|bullet|bullets|sentence|sentences|format|banned|negative|omit|omits|omitted|follow|follows|followed|violate|violates|violated|break|breaks|broke|broken|limit|limits|limited)\b/i;
const COVERAGE_ACCURACY_PATTERN =
  /\b(?:official|source|sources|website|websites|verified|verify|fact|facts|factual|date|dates|year|years|incorrect|accurate|accurately|inaccurate|contradict|contradicts|contradicted|unsupported|cannot\s+be\s+verified|conflicting)\b/i;
const COVERAGE_NATURALNESS_PATTERN =
  /\b(?:tone|polite|casual|formal|informal|natural|unnatural|literal|translation|phrasing|consistent|inconsistent|awkward|awkwardly)\b/i;

const DOT_PLACEHOLDER = '\uE000';

function maskDots(match: string): string {
  return match.replace(/\./g, DOT_PLACEHOLDER);
}

function maskDotsForSentenceSplit(text: string): string {
  return text
    .replace(/^\s*\d+\.\s+/, (m) => maskDots(m))
    .replace(URL_PATTERN, maskDots)
    .replace(DOMAIN_PATTERN, maskDots)
    .replace(FILENAME_EXT_PATTERN, maskDots)
    .replace(/(?<=\d)\.(?=\d)/g, DOT_PLACEHOLDER)
    .replace(ABBREVIATION_PATTERN, maskDots);
}

function maskUrlsWithSpaces(text: string): string {
  return text.replace(URL_PATTERN, (m) => '_'.repeat(m.length));
}

function splitLineIntoSentences(line: string): string[] {
  const trimmed = line.trim();
  if (!trimmed) {
    return [];
  }

  const masked = maskDotsForSentenceSplit(trimmed);
  const rawSegments = masked.split(/(?<=[.!?]["')\]”’]*)\s+/);

  return rawSegments
    .map((segment) => segment.replaceAll(DOT_PLACEHOLDER, '.').trim())
    .filter((segment) => segment.length > 0);
}

function expectsAn(rawWord: string): boolean | null {
  const base = rawWord.split('-')[0] || rawWord;
  if (!/^[A-Za-z]+$/.test(base)) {
    return null;
  }

  if (base.length >= 2 && base === base.toUpperCase()) {
    if (CONSONANT_SOUND_ACRONYMS.has(base)) {
      return false;
    }
    if (VOWEL_SOUND_ACRONYMS.has(base)) {
      return true;
    }
    return null;
  }

  if (base.length === 1) {
    return /^[aefhilmnorsx]$/i.test(base);
  }

  if (SILENT_H_PATTERN.test(base)) {
    return true;
  }

  if (CONSONANT_U_O_EU_PATTERN.test(base)) {
    return false;
  }

  return /^[aeiou]/i.test(base);
}

function checkLowercaseStart(sentence: string, sentenceIndex: number): RationaleIssue | null {
  const withoutBullet = sentence.replace(/^(?:[-*•·]\s+|\d+[.)]\s+)/, '').trim();
  if (!withoutBullet) {
    return null;
  }

  // Ignore parentheticals, brackets, code/quotes, URLs, domains, and common lowercase abbreviations.
  if (
    /^[([{`"']/.test(withoutBullet) ||
    /^(?:https?:\/\/|www\.)/i.test(withoutBullet) ||
    /^[a-z0-9-]+\.[a-z]{2,}/i.test(withoutBullet) ||
    /^(?:e\.g\.|i\.e\.|etc\.|vs\.)/i.test(withoutBullet)
  ) {
    return null;
  }

  // Ignore code-like identifiers (camelCase, snake_case, kebab-case)
  const firstToken = withoutBullet.split(/\s+/)[0] || '';
  if (/[_`]/.test(firstToken) || /^[a-z]+[A-Z]/.test(firstToken)) {
    return null;
  }

  const match = withoutBullet.match(/^([a-z][a-z'’]*)\b/);
  if (!match) {
    return null;
  }

  return {
    id: 'lowercase-sentence-start',
    category: 'mechanics',
    severity: 'error',
    match: match[1],
    sentenceIndex,
    messageKo: '문장 첫 글자는 대문자로 시작해야 합니다.',
    hintEn: `Capitalize "${match[1]}" at the start of the sentence.`,
  };
}

function checkMisusedOtherwise(sentence: string, sentenceIndex: number): RationaleIssue | null {
  const match = sentence.match(MISUSED_OTHERWISE_PATTERN);
  if (!match) {
    return null;
  }

  return {
    id: 'misused-otherwise',
    category: 'style',
    severity: 'warning',
    match: match[0].trim(),
    sentenceIndex,
    messageKo:
      '"Otherwise"는 "그렇지 않으면"이라는 뜻입니다. Response A와 B를 비교·대조할 때는 "In contrast," 또는 "On the other hand,"를 쓰세요.',
    hintEn:
      'Replace "Otherwise," with "In contrast," or "On the other hand," when contrasting Response A and Response B.',
  };
}

function checkArticles(sentence: string, sentenceIndex: number, issues: RationaleIssue[]): void {
  const masked = maskUrlsWithSpaces(sentence);
  ARTICLE_A_AN_PATTERN.lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = ARTICLE_A_AN_PATTERN.exec(masked)) !== null) {
    const article = match[1];
    const nextWord = match[2];
    const before = masked.slice(0, match.index);

    if (article === 'A' && LABEL_PRECEDER_PATTERN.test(before)) {
      continue;
    }

    if (article === 'A' && NON_ARTICLE_FOLLOWERS.has(nextWord.toLowerCase())) {
      continue;
    }

    if (article.toLowerCase() === 'a' && NON_ARTICLE_FOLLOWERS.has(nextWord.toLowerCase())) {
      continue;
    }

    const shouldUseAn = expectsAn(nextWord);
    if (shouldUseAn === null) {
      continue;
    }

    const usedAn = article.toLowerCase() === 'an';
    if (shouldUseAn && !usedAn) {
      issues.push({
        id: 'article-a-an',
        category: 'grammar',
        severity: 'error',
        match: `${article} ${nextWord}`,
        sentenceIndex,
        messageKo: '모음 발음 앞에서는 관사 "a" 대신 "an"을 사용해야 합니다.',
        hintEn: `Use "an ${nextWord}" instead of "${article} ${nextWord}".`,
      });
    } else if (!shouldUseAn && usedAn) {
      issues.push({
        id: 'article-a-an',
        category: 'grammar',
        severity: 'error',
        match: `${article} ${nextWord}`,
        sentenceIndex,
        messageKo: '자음 발음 앞에서는 관사 "an" 대신 "a"를 사용해야 합니다.',
        hintEn: `Use "a ${nextWord}" instead of "${article} ${nextWord}".`,
      });
    }
  }
}

function checkSvaMissingS(sentence: string, sentenceIndex: number, issues: RationaleIssue[]): void {
  const masked = maskUrlsWithSpaces(sentence);
  SVA_MISSING_S_PATTERN.lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = SVA_MISSING_S_PATTERN.exec(masked)) !== null) {
    const before = masked.slice(0, match.index);
    if (SVA_EXEMPT_PRECEDER_PATTERN.test(before)) {
      continue;
    }

    issues.push({
      id: 'sva-missing-s',
      category: 'grammar',
      severity: 'error',
      match: match[0],
      sentenceIndex,
      messageKo:
        '3인칭 단수 주어 뒤 현재시제 동사에는 -s/-es(또는 has / does not)를 붙여야 합니다.',
      hintEn: `Check 3rd-person singular verb agreement in "${match[0]}".`,
    });
  }
}

function checkRegexRule(
  text: string,
  pattern: RegExp,
  sentenceIndex: number,
  issues: RationaleIssue[],
  template: Omit<RationaleIssue, 'match' | 'sentenceIndex'>
): void {
  pattern.lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = pattern.exec(text)) !== null) {
    issues.push({
      ...template,
      match: match[0],
      sentenceIndex,
    });
  }
}

function checkSpacing(sentence: string, sentenceIndex: number, issues: RationaleIssue[]): void {
  const withoutUrls = maskUrlsWithSpaces(sentence);

  checkRegexRule(withoutUrls, / {2,}/g, sentenceIndex, issues, {
    id: 'double-space',
    category: 'mechanics',
    severity: 'warning',
    messageKo: '단어 사이에 공백이 두 번 이상 연속 입력되었습니다.',
    hintEn: 'Use a single space between words.',
  });

  checkRegexRule(withoutUrls, /\s+([,.])(?!\d)/g, sentenceIndex, issues, {
    id: 'space-before-punctuation',
    category: 'mechanics',
    severity: 'warning',
    messageKo: '쉼표(,)나 마침표(.) 앞에는 공백을 넣지 않습니다.',
    hintEn: 'Remove the extra space before the comma or period.',
  });

  const maskedDots = maskDotsForSentenceSplit(sentence);
  const missingSpacePattern = /([,.])([A-Za-z])/g;
  missingSpacePattern.lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = missingSpacePattern.exec(maskedDots)) !== null) {
    const start = Math.max(0, match.index - 12);
    const end = Math.min(sentence.length, match.index + 14);
    const snippet = sentence.slice(start, end).trim();

    issues.push({
      id: 'missing-space-after-punctuation',
      category: 'mechanics',
      severity: 'warning',
      match: snippet,
      sentenceIndex,
      messageKo: '쉼표(,)나 마침표(.) 뒤에 띄어쓰기가 빠졌습니다.',
      hintEn: 'Add a space after the comma or period.',
    });
  }
}

function computeCoverage(text: string): RationaleCoverage {
  return {
    conclusion: COVERAGE_RESPONSE_PATTERN.test(text) && COVERAGE_CONCLUSION_TERM_PATTERN.test(text),
    instructions: COVERAGE_INSTRUCTIONS_PATTERN.test(text),
    accuracy: COVERAGE_ACCURACY_PATTERN.test(text),
    naturalness: COVERAGE_NATURALNESS_PATTERN.test(text),
  };
}

export function lintRationale(rawText: string): RationaleLintResult {
  const normalized = rawText.replace(/\r\n?/g, '\n');

  if (normalized.trim().length === 0) {
    return {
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
    };
  }

  const issues: RationaleIssue[] = [];
  const lines = normalized.split('\n');
  let sentenceIndex = 0;

  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (!line) {
      continue;
    }

    const sentences = splitLineIntoSentences(line);
    let lastSentenceIndexInLine = sentenceIndex;

    for (const sentence of sentences) {
      sentenceIndex += 1;
      lastSentenceIndexInLine = sentenceIndex;

      const lowerIssue = checkLowercaseStart(sentence, sentenceIndex);
      if (lowerIssue) {
        issues.push(lowerIssue);
      }

      const otherwiseIssue = checkMisusedOtherwise(sentence, sentenceIndex);
      if (otherwiseIssue) {
        issues.push(otherwiseIssue);
      }

      const urlMasked = maskUrlsWithSpaces(sentence);

      checkRegexRule(urlMasked, REPEATED_WORD_PATTERN, sentenceIndex, issues, {
        id: 'repeated-word',
        category: 'mechanics',
        severity: 'error',
        messageKo: '같은 단어가 연속으로 중복되었습니다.',
        hintEn: 'Remove the duplicated consecutive word.',
      });

      checkRegexRule(urlMasked, LOWERCASE_RESPONSE_LABEL_PATTERN, sentenceIndex, issues, {
        id: 'lowercase-response-label',
        category: 'mechanics',
        severity: 'error',
        messageKo: '응답 라벨은 항상 "Response A" / "Response B"처럼 대문자로 통일하세요.',
        hintEn: 'Capitalize the response label ("Response A" / "Response B").',
      });

      checkArticles(sentence, sentenceIndex, issues);
      checkSvaMissingS(sentence, sentenceIndex, issues);

      checkRegexRule(urlMasked, BE_PLUS_BARE_VERB_PATTERN, sentenceIndex, issues, {
        id: 'be-plus-bare-verb',
        category: 'grammar',
        severity: 'error',
        messageKo:
          'be동사(is/are) 뒤에 동사원형을 바로 쓸 수 없습니다. 일반동사 현재형으로 고치세요.',
        hintEn: 'Remove "is/are" and use the active verb directly (e.g. "Response B violates...").',
      });

      checkRegexRule(urlMasked, UNCOUNTABLE_PLURAL_PATTERN, sentenceIndex, issues, {
        id: 'uncountable-plural',
        category: 'grammar',
        severity: 'error',
        messageKo: '불가산 명사는 복수형(-s)으로 쓰지 않습니다.',
        hintEn:
          'Use the singular uncountable form (information, evidence, advice, feedback, knowledge).',
      });

      checkRegexRule(urlMasked, REDUNDANT_PREPOSITION_PATTERN, sentenceIndex, issues, {
        id: 'redundant-preposition',
        category: 'grammar',
        severity: 'error',
        messageKo: '타동사 뒤에 불필요한 전치사(about/with)가 붙었습니다.',
        hintEn: 'Use the transitive verb directly without "about" or "with".',
      });

      checkRegexRule(urlMasked, EXCEPT_ONLY_ORDINAL_PATTERN, sentenceIndex, issues, {
        id: 'except-only-ordinal',
        category: 'grammar',
        severity: 'error',
        messageKo:
          '조건·불릿을 지목할 때는 "except for the third condition"처럼 "the"를 붙이고, "except only"처럼 중복된 한정어를 쓰지 마세요.',
        hintEn: 'Use "except for the third condition" (add "the", drop redundant "only").',
      });

      checkSpacing(sentence, sentenceIndex, issues);

      checkRegexRule(urlMasked, SUBJECTIVE_HEDGING_PATTERN, sentenceIndex, issues, {
        id: 'subjective-hedging',
        category: 'style',
        severity: 'warning',
        messageKo: '주관적·감정적 표현은 피하고 객관적 근거 중심으로 작성하세요.',
        hintEn: 'State the comparison objectively without personal hedging.',
      });

      checkRegexRule(urlMasked, VAGUE_INTENSIFIER_PATTERN, sentenceIndex, issues, {
        id: 'vague-intensifier',
        category: 'style',
        severity: 'warning',
        messageKo: '모호하거나 과장된 강조어 대신 구체적 사실과 오류 위치를 명시하세요.',
        hintEn: 'Avoid vague intensifiers; cite specific facts, constraints, or phrasing.',
      });

      checkRegexRule(urlMasked, ABSTRACT_CONDITION_SUMMARY_PATTERN, sentenceIndex, issues, {
        id: 'abstract-condition-summary',
        category: 'style',
        severity: 'warning',
        messageKo:
          '숫자만 나열한 조건 요약("matches 2 of the 3 conditions")은 DA 리뷰어가 반려합니다. 어떤 구체적 사실·단어·형식 규칙이 깨졌는지 명시하세요.',
        hintEn:
          'Replace the number-only summary with the concrete fact, banned word, or format rule that was broken.',
      });

      checkRegexRule(urlMasked, AI_CLICHE_PATTERN, sentenceIndex, issues, {
        id: 'ai-cliche',
        category: 'style',
        severity: 'warning',
        messageKo:
          'AI 생성 문구로 오해받기 쉬운 상투적 표현입니다. 간결하고 직접적인 문장으로 바꾸세요.',
        hintEn: 'Avoid AI-cliché transitions; state your evaluation directly.',
      });

      checkRegexRule(urlMasked, WEAK_PASSIVE_PATTERN, sentenceIndex, issues, {
        id: 'weak-passive',
        category: 'style',
        severity: 'warning',
        messageKo:
          '약한 수동태 대신 응답을 주어로 한 능동태를 권장합니다 (예: Response B violates...).',
        hintEn: 'Prefer active voice with the response as subject (e.g. "Response B violates...").',
      });
    }

    // Check missing terminal punctuation at the end of a non-empty paragraph/line
    if (!/[.!?]["')\]”’]*$/.test(line)) {
      const tail = line.length > 28 ? `…${line.slice(-28)}` : line;
      issues.push({
        id: 'missing-terminal-punctuation',
        category: 'mechanics',
        severity: 'error',
        match: tail,
        sentenceIndex: lastSentenceIndexInLine || 1,
        messageKo: '문단(문장) 끝에 마침표(.), 물음표(?), 느낌표(!)가 빠졌습니다.',
        hintEn: 'End the sentence with terminal punctuation (., ?, or !).',
      });
    }
  }

  let errorCount = 0;
  let warningCount = 0;
  for (const issue of issues) {
    if (issue.severity === 'error') {
      errorCount += 1;
    } else {
      warningCount += 1;
    }
  }

  return {
    issues,
    coverage: computeCoverage(normalized),
    summary: {
      errorCount,
      warningCount,
      sentenceCount: sentenceIndex,
    },
  };
}
