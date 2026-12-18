// Sets data-theme before first paint: stored 'f1stories-theme', then OS preference, then dark.
// Loaded blocking in <head> as an external file so the CSP needs no 'unsafe-inline'.
(() => {
  const root = document.documentElement;
  const KEY = 'f1stories-theme';
  const LEGACY = 'theme';
  const BG = { light: '#f2eee4', dark: '#1b1a19' };
  const valid = (v) => v === 'light' || v === 'dark';
  let stored = null;
  try {
    stored = localStorage.getItem(KEY);
    const legacy = localStorage.getItem(LEGACY);
    if (valid(legacy)) {
      if (stored === null) {
        localStorage.setItem(KEY, legacy);
        stored = legacy;
      }
      localStorage.removeItem(LEGACY);
    }
  } catch {}
  const apply = (theme) => {
    root.dataset.theme = theme;
    const icon = document.querySelector('[data-brand-icon]');
    if (icon) icon.href = icon.href.replace(/favicon-(light|dark)-32\.png/, `favicon-${theme}-32.png`);
    document.querySelector('meta[name="theme-color"]')?.setAttribute('content', BG[theme]);
    for (const b of document.querySelectorAll('[data-theme-toggle]'))
      b.setAttribute('aria-pressed', String(theme === 'dark'));
  };
  apply(valid(stored) ? stored : matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark');
  document.addEventListener('DOMContentLoaded', () => apply(root.dataset.theme));
  document.addEventListener('click', (e) => {
    if (!(e.target instanceof Element) || !e.target.closest('[data-theme-toggle]')) return;
    const next = root.dataset.theme === 'dark' ? 'light' : 'dark';
    apply(next);
    try {
      localStorage.setItem(KEY, next);
    } catch {}
  });
})();
