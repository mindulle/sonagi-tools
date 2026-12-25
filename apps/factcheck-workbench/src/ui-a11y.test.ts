import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const here = dirname(fileURLToPath(import.meta.url));
const publicDir = resolve(here, '..', 'public');

const html = readFileSync(resolve(publicDir, 'index.html'), 'utf-8');
const css = readFileSync(resolve(publicDir, 'styles.css'), 'utf-8');
const appJs = readFileSync(resolve(publicDir, 'app.js'), 'utf-8');
const faviconSvg = readFileSync(resolve(publicDir, 'favicon.svg'), 'utf-8');

describe('Fact-Check Workbench P0 UI/A11y/Motion invariants', () => {
  it('keeps topbar non-sticky to avoid scroll overlaps across viewports', () => {
    const topbarBlock = css.match(/\.topbar\s*\{[^}]*\}/);
    expect(topbarBlock).not.toBeNull();
    expect(topbarBlock?.[0]).not.toMatch(/position\s*:\s*sticky/i);
  });

  it('uses >= 12px font tokens everywhere in styles.css (no 2xs/3xs micro-text)', () => {
    expect(css).not.toMatch(/--mds-font-size-(2xs|3xs)/);
    expect(css).not.toMatch(/--mds-typography-caption-fontSize/);
  });

  it('applies Korean word-break: keep-all on prose and heading elements', () => {
    expect(css).toMatch(/h1,[\s\S]*?th\s*\{[^}]*word-break:\s*keep-all;/);
    expect(css).not.toMatch(/word-break:\s*normal;/);
  });

  it('enforces >= 40px desktop / >= 44px mobile tap targets including checkboxes', () => {
    expect(css).toMatch(/--fcw-tap-min:\s*var\(--mds-spacing-10\);/);
    expect(css).toMatch(
      /@media\s*\(max-width:\s*640px\)\s*\{[\s\S]*?--fcw-tap-min:\s*var\(--mds-touch-min\);/
    );
    const checkboxBlock = css.match(/\.launcher-check-wrap input\[type='checkbox'\]\s*\{[^}]*\}/);
    expect(checkboxBlock).not.toBeNull();
    expect(checkboxBlock?.[0]).toMatch(/min-width:\s*var\(--fcw-tap-min\);/);
    expect(checkboxBlock?.[0]).toMatch(/min-height:\s*var\(--fcw-tap-min\);/);
  });

  it('uses explicit single-role color CSS transitions without transition-all or mixed box-shadow', () => {
    const transitionMatches = [...css.matchAll(/transition\s*:\s*([^;]+);/g)];
    expect(transitionMatches.length).toBeGreaterThan(0);
    for (const [, value] of transitionMatches) {
      expect(value).not.toMatch(/\ball\b/i);
      expect(value).not.toMatch(/box-shadow/i);
    }
  });

  it('provides accessible labels on static and dynamically created inputs', () => {
    expect(html).toContain('for="access-key-input"');
    expect(html).toContain('for="query-input"');
    expect(appJs).toContain("checkbox.setAttribute('aria-label', `${item.label} 선택`)");
    expect(appJs).toContain("input.setAttribute('aria-label', `제약조건 #${index + 1}`)");
    expect(appJs).toContain("removeBtn.setAttribute('aria-label', `제약조건 #${index + 1} 삭제`)");
  });
});

describe('Fact-Check Workbench Stage 2 quality upgrades', () => {
  it('keeps the Quota Guard access key panel collapsed by default on initial load and toggles via aria-expanded', () => {
    expect(html).toContain('id="access-banner"');
    expect(html).toContain('class="access-banner hidden"');
    expect(html).toContain('id="access-key-close"');

    const loadHealthBlock = appJs.match(
      /async function loadHealth\(\)[\s\S]*?strip\.replaceChildren/
    );
    expect(loadHealthBlock).not.toBeNull();
    expect(loadHealthBlock?.[0]).toContain('setAccessBannerOpen(false)');
    expect(loadHealthBlock?.[0]).not.toContain('showAccessBanner()');

    expect(appJs).toContain("chip.setAttribute('aria-expanded', String(open))");
    expect(appJs).toContain("chip.setAttribute('aria-controls', 'access-banner')");
    expect(appJs).toContain('if (response.status === 401)');
    expect(appJs).toContain('showAccessBanner();');
  });

  it('provides 1-click offline sample verification presets with 예시 미리보기 badge while preserving live API search', () => {
    expect(appJs).toContain('개인정보 보호법 제15조');
    expect(appJs).toContain('경복궁 근정전');
    expect(appJs).toContain('한글 맞춤법 띄어쓰기');
    expect(appJs).toContain('예시 미리보기');
    expect(appJs).toContain('renderIdleResults()');
    expect(appJs).toContain('renderSamplePreview(');
    expect(appJs).toContain(
      'const url = `/api/search?q=${encodeURIComponent(query)}&preset=${encodeURIComponent(currentPreset)}`;'
    );
  });

  it('refines masthead editorial typography, tabular counters, and single primary accent restraint', () => {
    expect(html).toContain('class="brand-title-row"');
    expect(html).toContain('0% AI · ZERO LLM');
    const h1Block = css.match(/\.brand h1\s*\{[^}]*\}/);
    expect(h1Block).not.toBeNull();
    expect(h1Block?.[0]).toContain('var(--mds-font-serif)');

    const metricValueBlock = css.match(/\.metric-box dd\s*\{[^}]*\}/);
    expect(metricValueBlock).not.toBeNull();
    expect(metricValueBlock?.[0]).toContain('font-variant-numeric: tabular-nums;');

    const primaryCtaOccurrences = html.match(/btn-primary/g) ?? [];
    expect(primaryCtaOccurrences).toHaveLength(1);
    expect(appJs).not.toContain('btn-primary');
  });
});

describe('Mindulle Option 1 (THE SINGLE SEED) brand sync', () => {
  it('wires PWA icon.svg in index.html and retains canonical Option 1 responsive favicon.svg', () => {
    expect(html).not.toContain('href="data:,"');
    expect(html).toContain('<link rel="icon" href="/icon.svg" type="image/svg+xml" />');
    expect(faviconSvg).toContain('Option 1: THE SINGLE SEED');
    expect(faviconSvg).toContain('M 14.4 20.2 A 19.2 19.2 0 0 1 49.6 20.2');
    expect(faviconSvg).toContain('M 22.4 28.2 A 11.2 11.2 0 0 1 41.6 28.2');
    expect(faviconSvg).toContain('x1="32" y1="15.4" x2="32" y2="47.4"');
    expect(faviconSvg).toContain('cx="32" cy="53" r="3.8"');
  });

  it('renders a quiet Option 1 brand emblem in the header linking to Atelier', () => {
    expect(html).toContain('class="brand-mark-link"');
    expect(html).toContain('href="https://atelier.sonagi.space/"');
    expect(html).toContain('title="Mindulle Studio"');
    expect(html).toContain('class="brand-mark-svg"');
    expect(html).toContain('d="M 14.4 20.2 A 19.2 19.2 0 0 1 49.6 20.2"');
    expect(css).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
  });

  it('renders the minimalist 4-surface Mindulle Studio family footer', () => {
    expect(html).toContain('class="studio-footer"');
    expect(html).toContain('MINDULLE STUDIO');
    expect(html).toContain('class="studio-footer-mark"');
    expect(html).toContain('href="https://atelier.sonagi.space/"');
    expect(html).toContain('href="https://design.sonagi.space/"');
    expect(html).toContain('href="https://blog.sonagi.space/"');
    expect(html).toContain('href="https://github.com/mindulle"');
  });
});
