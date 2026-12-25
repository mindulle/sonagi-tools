import type { LauncherItem, PresetKey } from './types';

export const PRESET_LABELS: Record<PresetKey, string> = {
  all: '전체',
  place: '장소·교통',
  law: '법령·공공',
  korean: '한국사·국어',
  tech: 'IT·글로벌',
};

const PRESET_DEFAULT_IDS: Record<PresetKey, ReadonlySet<string>> = {
  all: new Set(['google-pure', 'naver-map', 'law-go-kr', 'stdict', 'wiki-ko']),
  place: new Set(['google-pure', 'naver-map', 'kakao-map']),
  law: new Set(['google-pure', 'law-go-kr', 'wiki-ko']),
  korean: new Set(['google-pure', 'stdict', 'encykorea', 'wiki-ko']),
  tech: new Set(['google-pure', 'wiki-en', 'wiki-ko']),
};

export function normalizePreset(raw: string | null | undefined): PresetKey {
  switch (raw) {
    case 'place':
    case 'law':
    case 'korean':
    case 'tech':
    case 'all':
      return raw;
    default:
      return 'all';
  }
}

export function buildLauncherUrls(query: string, preset: PresetKey = 'all'): LauncherItem[] {
  const trimmed = query.trim();
  const encoded = encodeURIComponent(trimmed);
  const defaults = PRESET_DEFAULT_IDS[preset];

  return [
    {
      id: 'google-pure',
      label: 'Google 순수 웹 (udm=14)',
      category: '공통',
      url: `https://www.google.com/search?q=${encoded}&udm=14`,
      description: 'AI Overview 비활성화 순수 웹 검색 결과',
      defaultChecked: defaults.has('google-pure'),
    },
    {
      id: 'naver-map',
      label: '네이버 지도',
      category: '장소·교통',
      url: `https://map.naver.com/p/search/${encoded}`,
      description: '공식 네이버 지도 장소·도로명·영업정보 검색',
      defaultChecked: defaults.has('naver-map'),
    },
    {
      id: 'kakao-map',
      label: '카카오맵',
      category: '장소·교통',
      url: `https://map.kakao.com/?q=${encoded}`,
      description: '공식 카카오맵 장소·교통 검색',
      defaultChecked: defaults.has('kakao-map'),
    },
    {
      id: 'law-go-kr',
      label: '국가법령정보센터',
      category: '법령·공공',
      url: `https://www.law.go.kr/lsSc.do?query=${encoded}`,
      description: '법제처 공식 현행 법령·시행일 원문 검색',
      defaultChecked: defaults.has('law-go-kr'),
    },
    {
      id: 'stdict',
      label: '표준국어대사전',
      category: '한국사·국어',
      url: `https://kdict.korean.go.kr/standard/search/searchResult.do?searchKeyword=${encoded}`,
      description: '국립국어원 공식 표준어·뜻풀이·맞춤법 검색',
      defaultChecked: defaults.has('stdict'),
    },
    {
      id: 'encykorea',
      label: '한국민족문화대백과사전',
      category: '한국사·국어',
      url: `https://encykorea.aks.ac.kr/Search/List?searchKeyword=${encoded}`,
      description: '한국학중앙연구원 공식 한국사·문화 백과',
      defaultChecked: defaults.has('encykorea'),
    },
    {
      id: 'wiki-ko',
      label: '위키백과 (KO)',
      category: '백과·참고',
      url: `https://ko.wikipedia.org/w/index.php?search=${encoded}`,
      description: '한국어 위키백과 문서 및 각주 출처 탐색',
      defaultChecked: defaults.has('wiki-ko'),
    },
    {
      id: 'wiki-en',
      label: 'Wikipedia (EN)',
      category: 'IT·글로벌',
      url: `https://en.wikipedia.org/w/index.php?search=${encoded}`,
      description: '영문 위키백과 원문 및 글로벌 레퍼런스 탐색',
      defaultChecked: defaults.has('wiki-en'),
    },
  ];
}
