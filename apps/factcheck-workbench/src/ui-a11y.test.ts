import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const here = dirname(fileURLToPath(import.meta.url));
const publicDir = resolve(here, '..', 'public');

const html = readFileSync(resolve(publicDir, 'index.html'), 'utf-8');
const css = readFileSync(resolve(publicDir, 'styles.css'), 'utf-8');
const appJs = readFileSync(resolve(publicDir, 'app.js'), 'utf-8');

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
