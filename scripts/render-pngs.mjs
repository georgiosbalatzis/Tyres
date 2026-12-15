import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { chromium } from '@playwright/test';

const chunks = [];
for await (const chunk of process.stdin) chunks.push(chunk);
const batch = JSON.parse(Buffer.concat(chunks).toString('utf8'));

const ORIGIN = 'http://tyres.local';
const TYPES = { '.html': 'text/html', '.css': 'text/css', '.woff2': 'font/woff2', '.svg': 'image/svg+xml' };
const browser = await chromium.launch();
const ogPage = await browser.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 1 });
const panelPage = await browser.newPage({
  viewport: { width: batch.panelWidth + 2 * batch.panelMargin, height: 1200 },
  deviceScaleFactor: batch.panelScale,
});

await panelPage.route(`${ORIGIN}/**`, async (route) => {
  const rel = decodeURIComponent(new URL(route.request().url()).pathname).slice(batch.base.length);
  const file = path.join(batch.outDir, rel.endsWith('/') || rel === '' ? `${rel}index.html` : rel);
  try {
    await route.fulfill({
      body: await readFile(file),
      contentType: TYPES[path.extname(file)] ?? 'application/octet-stream',
    });
  } catch {
    await route.fulfill({ status: 404, body: '' });
  }
});

let ogCount = 0;
let panelCount = 0;
for (const job of batch.jobs) {
  await mkdir(path.dirname(job.outFile), { recursive: true });
  if (job.kind === 'og') {
    await ogPage.setContent(job.html, { waitUntil: 'load' });
    await ogPage.evaluate(() => document.fonts.ready);
    await writeFile(job.outFile, await ogPage.screenshot({ type: 'png' }));
    ogCount++;
  } else {
    const res = await panelPage.goto(`${ORIGIN}${job.pagePath}`);
    if (!res?.ok()) throw new Error(`embed page missing: ${job.pagePath}`);
    await panelPage.addStyleTag({
      content: `.e-root{min-height:0;padding:${batch.panelMargin}px}.e-open{display:none}.e-site[hidden]{display:inline}`,
    });
    await panelPage.evaluate(() => document.fonts.ready);
    await writeFile(job.outFile, await panelPage.locator('.e-root').screenshot({ type: 'png' }));
    panelCount++;
  }
}

await browser.close();
console.log(`og: ${ogCount} card(s), img: ${panelCount} panel image(s)`);
