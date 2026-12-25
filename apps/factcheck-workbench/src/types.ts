export interface AssetsBinding {
  fetch(request: Request | string): Promise<Response>;
}

export interface ExecutionContext {
  waitUntil(promise: Promise<unknown>): void;
  passThroughOnException(): void;
}

export interface Env {
  ASSETS?: AssetsBinding;
  KAKAO_REST_API_KEY?: string;
  LAW_OC?: string;
  STDICT_API_KEY?: string;
  NAVER_CLIENT_ID?: string;
  NAVER_CLIENT_SECRET?: string;
  SEARXNG_BASE_URL?: string;
  SEARXNG_AUTH_TOKEN?: string;
  WORKBENCH_ACCESS_KEY?: string;
}

export type PresetKey = 'all' | 'place' | 'law' | 'korean' | 'tech';

export type ProviderId =
  'wikipedia' | 'kakao-local' | 'naver-search' | 'law' | 'stdict' | 'searxng';

export type ProviderStatus = 'live' | 'unconfigured' | 'empty' | 'error';

export type NaverSearchType = 'local' | 'encyc' | 'webkr';

export type WikiLang = 'ko' | 'en';

export interface ProviderOptions {
  fetchFn?: typeof fetch;
  signal?: AbortSignal;
  siteOrigin?: string;
}

export interface LauncherItem {
  id: string;
  label: string;
  category: string;
  url: string;
  description: string;
  defaultChecked: boolean;
}

export interface WikiArticle {
  lang: WikiLang;
  title: string;
  extract: string;
  url: string;
  externalLinks: string[];
}

export interface KakaoPlace {
  placeName: string;
  category: string;
  roadAddress: string;
  address: string;
  phone: string;
  placeUrl: string;
  x: string;
  y: string;
}

export interface NaverItem {
  type: NaverSearchType;
  title: string;
  description: string;
  address: string;
  roadAddress: string;
  category: string;
  link: string;
}

export interface LawItem {
  lawName: string;
  ministry: string;
  promulgationDate: string;
  enforcementDate: string;
  revisionType: string;
  lawType: string;
  detailUrl: string;
}

export interface StdictItem {
  word: string;
  pos: string;
  definitions: string[];
  link: string;
}

export interface SearxngItem {
  title: string;
  url: string;
  content: string;
  engines: string[];
  publishedDate?: string;
}

export interface ProviderResult<T = unknown> {
  provider: ProviderId;
  subType?: string;
  label: string;
  status: ProviderStatus;
  items: T[];
  fallbackUrl: string;
  fallbackLabel: string;
  message?: string;
  elapsedMs?: number;
}

export interface ProviderHealth {
  id: ProviderId;
  label: string;
  configured: boolean;
  requiresKey: boolean;
  docsUrl: string;
}

export interface HealthResponse {
  ok: true;
  aiFree: true;
  accessProtected: boolean;
  providers: ProviderHealth[];
}

export interface UnifiedSearchResponse {
  query: string;
  preset: PresetKey;
  aiFree: true;
  launcherUrls: LauncherItem[];
  results: ProviderResult[];
  verifiedSourceCount: number;
  notice?: string;
}

export interface TextMetrics {
  charsWithSpaces: number;
  charsWithoutSpaces: number;
  words: number;
  sentences: number;
  bulletItems: number;
  paragraphs: number;
}

export type RationaleIssueCategory = 'grammar' | 'style' | 'mechanics';

export type RationaleIssueSeverity = 'error' | 'warning';

export interface RationaleIssue {
  id: string;
  category: RationaleIssueCategory;
  severity: RationaleIssueSeverity;
  match: string;
  sentenceIndex: number;
  messageKo: string;
  hintEn: string;
}

export interface RationaleCoverage {
  conclusion: boolean;
  instructions: boolean;
  accuracy: boolean;
  naturalness: boolean;
}

export interface RationaleLintSummary {
  errorCount: number;
  warningCount: number;
  sentenceCount: number;
}

export interface RationaleLintResult {
  issues: RationaleIssue[];
  coverage: RationaleCoverage;
  summary: RationaleLintSummary;
}
