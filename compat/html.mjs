// HTML check: the page rust-rsc renders on the server must contain exactly
// the markup React's own server renderer (react-dom/static) writes for the
// same tree, and the Flight payload inlined in its scripts must be the
// plain payload, unchanged.
//
// Run: NODE_ENV=production node html.mjs

// The rust-rsc client registry installs the globals the Flight client needs,
// so it must load first.
import { registerClientComponents } from '../packages/rust-rsc/dist/registry.js';
import { createElement as h, use } from 'react';
import { readFileSync } from 'node:fs';
import { caseNames, reactDir, streamOf } from './shared.mjs';

const { createFromReadableStream } = await import('react-server-dom-webpack/client.browser');
const { prerender } = await import('react-dom/static.edge');

// rust-rsc can't run client components on the server, so it marks their
// boundary for client rendering with this digest (CLIENT_ONLY_DIGEST in
// crates/rust-rsc/src/html.rs). Make React's server do the same by throwing it.
const CLIENT_ONLY_DIGEST = 'rust-rsc:client';
function ClientOnly() {
  throw Object.assign(new Error('client component'), { digest: CLIENT_ONLY_DIGEST });
}
registerClientComponents({ VenueCard: ClientOnly, Stars: ClientOnly });

async function reactHtml(payload) {
  const tree = createFromReadableStream(streamOf(payload));
  function Root() {
    return use(tree);
  }
  const { prelude } = await prerender(h(Root), { onError: (error) => error?.digest });
  const html = await new Response(prelude).text();
  // React also preloads images from <head>. rust-rsc doesn't (a known,
  // documented difference: it only affects loading speed, not hydration).
  return html.replace(/<link rel="preload" as="image"[^>]*\/>/g, '');
}

// rust-rsc's inline Flight scripts: (self.__rust_rsc=self.__rust_rsc||[]).push("...")
const FLIGHT_SCRIPT = /<script>\(self\.__rust_rsc=self\.__rust_rsc\|\|\[\]\)\.push\(("(?:[^"\\]|\\.)*")\)<\/script>/g;

function splitRustPage(page) {
  const payload = [...page.matchAll(FLIGHT_SCRIPT)].map((m) => JSON.parse(m[1])).join('');
  // The fixtures use the shell `<head></head><!--rust-rsc-->`. React writes
  // hoisted elements (<title>, <meta>) before the markup instead.
  const markup = page.replace(FLIGHT_SCRIPT, '').replace(/^<head>([^]*?)<\/head>/, '$1');
  return { markup, payload };
}

if (process.env.NODE_ENV !== 'production') throw new Error('run with NODE_ENV=production');
const rustDir = new URL('./out/rust/', import.meta.url);

let failed = 0;
console.log(`React ${(await import('react')).version} (server-rendered HTML)\n`);
for (const name of caseNames) {
  const react = readFileSync(new URL(`${name}.rsc`, reactDir), 'utf8');
  const rustPayload = readFileSync(new URL(`${name}.rsc`, rustDir), 'utf8');
  const page = splitRustPage(readFileSync(new URL(`${name}.html`, rustDir), 'utf8'));
  const expected = await reactHtml(react);
  const sameHtml = page.markup === expected;
  const samePayload = page.payload === rustPayload;
  const ok = sameHtml && samePayload;
  if (!ok) failed++;
  console.log(
    `${ok ? 'PASS' : 'FAIL'}  ${name.padEnd(16)} html ${sameHtml ? 'identical' : 'DIFFERENT'}, ` +
      `inline payload ${samePayload ? 'intact' : 'DIFFERENT'}`,
  );
  if (!sameHtml) console.log(`  rust  html: ${page.markup}\n  react html: ${expected}`);
}
console.log(`\n${caseNames.length - failed}/${caseNames.length} cases render the same HTML as React`);
process.exit(failed ? 1 : 0);
