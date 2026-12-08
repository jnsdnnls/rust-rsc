// The same cases as crates/rust-rsc/examples/compat_fixtures.rs, written in JSX
// (well, createElement) and rendered by React's own Flight server.
//
// Run: NODE_ENV=production node --conditions react-server reference.mjs out/react

import { createElement as h, Fragment, Suspense } from 'react';
import { registerClientReference, renderToPipeableStream } from 'react-server-dom-webpack/server';
import { mkdirSync, writeFileSync } from 'node:fs';
import { Writable } from 'node:stream';

const client = (id) => registerClientReference(() => { throw new Error('client only'); }, id, 'default');
const VenueCard = client('VenueCard');
const Stars = client('Stars');
const manifest = Object.fromEntries(
  ['VenueCard', 'Stars'].map((id) => [`${id}#default`, { id, chunks: [], name: 'default', async: true }]),
);

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const later = (ms, make) => async function Later() { await sleep(ms); return make(); };

const cases = {
  simple: () => h('main', { className: 'grid' }, h('h1', null, 'Venues'), 'text $ and $$dollar'),
  'client-cards': () =>
    h('div', null,
      h(VenueCard, { name: 'Kasteel', n: 3, ok: true, tags: ['a', 'b'] }),
      h(VenueCard, { name: 'Hoeve', meta: { city: 'Gent', rating: 4.5 } })),
  'keyed-list': () => h('ul', null, ['a', 'b', 'c'].map((k) => h('li', { key: k }, k.toUpperCase()))),
  suspense: () => h('div', null, h(Suspense, { fallback: h('p', null, 'loading') }, h(later(30, () => h('p', null, 'loaded'))))),
  'suspense-order': () =>
    h('div', null,
      h(Suspense, { fallback: 'A…' }, h(later(120, () => h('p', null, 'slow')))),
      h(Suspense, { fallback: 'B…' }, h(later(30, () => h('p', null, 'fast'))))),
  nested: () =>
    h(Suspense, { fallback: 'outer…' },
      h(later(0, () => h('section', null,
        h(Suspense, { fallback: 'inner…' }, h(later(20, () => h(Stars, { value: 4.5 })))))))),
  fragment: () => h(Fragment, null, h('a', { href: '/x' }, 'x'), null, 5),
  'special-values': () =>
    h('div', { 'data-x': undefined, title: '$money' }, h(Stars, { value: NaN, max: Infinity, min: -0 })),
  'text-escaping': () => h('div', null, '$dollar', 'line\nbreak é 😀 <script>alert(1)</script>'),
  'client-children': () => h(VenueCard, { name: 'With kids' }, h('b', null, 'kid'), 'txt'),
  error: () =>
    h('div', null,
      h(Suspense, { fallback: h('p', null, 'fallback shown on error') },
        h(async function Boom() { await sleep(0); throw new Error('db down'); }))),
  'long-text': () => h('p', null, 'y'.repeat(1500)),
  'lazy-root': () => h(later(10, () => h('div', { id: 'root' }, 'async root'))),
};

function render(model) {
  return new Promise((resolve) => {
    let out = '';
    const sink = new Writable({
      write(chunk, _enc, cb) { out += chunk.toString(); cb(); },
      final(cb) { resolve(out); cb(); },
    });
    renderToPipeableStream(model, manifest, { onError: () => 'my-digest' }).pipe(sink);
  });
}

const dir = process.argv[2] ?? 'out/react';
mkdirSync(dir, { recursive: true });
for (const [name, make] of Object.entries(cases)) {
  writeFileSync(`${dir}/${name}.rsc`, await render(make()));
}
console.log(`wrote ${Object.keys(cases).length} reference payloads to ${dir}`);
