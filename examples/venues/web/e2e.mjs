// Browser test of the venues example: the Rust server must render a usable
// page without JavaScript, and React must hydrate it without errors.
//
// Start the server first (`cargo run -p venues-example --release`), then run
// `npm run e2e`. Uses the installed Chrome; set CHROME_PATH to use another.

import assert from 'node:assert/strict';
import { chromium } from 'playwright-core';

const BASE_URL = process.env.BASE_URL ?? 'http://127.0.0.1:3001';

const browser = await chromium.launch(
  process.env.CHROME_PATH ? { executablePath: process.env.CHROME_PATH } : { channel: 'chrome' },
);

try {
  await withoutJavaScript();
  await withJavaScript();
  console.log('e2e: all checks passed');
} finally {
  await browser.close();
}

async function withoutJavaScript() {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  await page.goto(`${BASE_URL}/?q=gent`);

  assert.equal(await page.title(), '“gent” · Wedding venues · rust-rsc');
  assert.equal(await page.locator('h1').textContent(), 'Wedding venues');
  assert.deepEqual(await page.locator('.card h2').allTextContents(), ['Kasteel Ter Hooie']);

  // The search box falls back to a plain form.
  await page.locator('input[name=q]').fill('brugge');
  await page.locator('input[name=q]').press('Enter');
  await page.waitForURL(/\?q=brugge$/);
  assert.ok((await page.locator('.card').count()) > 0, 'the form search shows results');
  await context.close();
  console.log('e2e: server-rendered page works without JavaScript');
}

async function withJavaScript() {
  const context = await browser.newContext();
  const page = await context.newPage();
  const problems = [];
  page.on('pageerror', (error) => problems.push(`page error: ${error.message}`));
  page.on('console', (message) => {
    if (message.type() === 'error' || message.type() === 'warning') {
      problems.push(`console ${message.type()}: ${message.text()}`);
    }
  });

  await page.goto(BASE_URL);
  // Remembered before hydration: React must reuse server-rendered nodes.
  await page.evaluate(() => {
    window.serverHeading = document.querySelector('h1');
  });

  const favorite = page.getByRole('button', { name: 'Add Kasteel Ter Hooie to favorites' });
  await favorite.click();
  await page.getByRole('button', { name: 'Remove Kasteel Ter Hooie from favorites' }).waitFor();
  assert.ok(
    await page.evaluate(() => window.serverHeading === document.querySelector('h1')),
    'hydration kept the server-rendered DOM',
  );

  await page.locator('.rating', { hasText: '★' }).first().waitFor();
  await page.locator('.availability h2', { hasText: 'Free this weekend' }).waitFor();

  await page.getByRole('searchbox', { name: 'Search venues' }).fill('gent');
  await page.waitForURL(/\?q=gent$/);
  await page.locator('.card h2').filter({ hasNotText: 'Kasteel Ter Hooie' }).first().waitFor({ state: 'detached' });
  assert.deepEqual(await page.locator('.card h2').allTextContents(), ['Kasteel Ter Hooie']);
  assert.equal(await page.title(), '“gent” · Wedding venues · rust-rsc');

  assert.deepEqual(problems, [], 'no errors or warnings in the browser');
  await context.close();
  console.log('e2e: hydration, client components and navigation work');
}
