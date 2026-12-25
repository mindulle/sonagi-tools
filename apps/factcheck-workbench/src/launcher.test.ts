import { describe, expect, it } from 'vitest';
import { buildLauncherUrls, normalizePreset } from './launcher';

describe('launcher URL builder', () => {
  it('builds encoded official URLs with &udm=14 for Google Pure Web', () => {
    const items = buildLauncherUrls('경복궁 개방 시간', 'all');
    const byId = new Map(items.map((item) => [item.id, item]));
    const encoded = encodeURIComponent('경복궁 개방 시간');

    expect(items).toHaveLength(8);
    expect(byId.get('google-pure')?.url).toBe(`https://www.google.com/search?q=${encoded}&udm=14`);
    expect(byId.get('naver-map')?.url).toBe(`https://map.naver.com/p/search/${encoded}`);
    expect(byId.get('kakao-map')?.url).toBe(`https://map.kakao.com/?q=${encoded}`);
    expect(byId.get('law-go-kr')?.url).toBe(`https://www.law.go.kr/lsSc.do?query=${encoded}`);
    expect(byId.get('stdict')?.url).toBe(
      `https://kdict.korean.go.kr/standard/search/searchResult.do?searchKeyword=${encoded}`
    );
    expect(byId.get('encykorea')?.url).toBe(
      `https://encykorea.aks.ac.kr/Search/List?searchKeyword=${encoded}`
    );
    expect(byId.get('wiki-ko')?.url).toBe(`https://ko.wikipedia.org/w/index.php?search=${encoded}`);
    expect(byId.get('wiki-en')?.url).toBe(`https://en.wikipedia.org/w/index.php?search=${encoded}`);
  });

  it('selects preset-appropriate default checkboxes', () => {
    const placeDefaults = buildLauncherUrls('서울역', 'place')
      .filter((item) => item.defaultChecked)
      .map((item) => item.id);
    expect(placeDefaults).toEqual(['google-pure', 'naver-map', 'kakao-map']);

    const koreanDefaults = buildLauncherUrls('갈무리', 'korean')
      .filter((item) => item.defaultChecked)
      .map((item) => item.id);
    expect(koreanDefaults).toEqual(['google-pure', 'stdict', 'encykorea', 'wiki-ko']);
  });

  it('normalizes unknown presets safely to all', () => {
    expect(normalizePreset('law')).toBe('law');
    expect(normalizePreset('tech')).toBe('tech');
    expect(normalizePreset('unknown')).toBe('all');
    expect(normalizePreset(null)).toBe('all');
  });
});
