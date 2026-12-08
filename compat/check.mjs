// Compatibility check: decode every payload rust-rsc produced with React's
// official Flight client, render it to HTML, and compare with the payload
// React's own server produced for the same tree.
//
// Run: NODE_ENV=production node check.mjs    production client vs out/rust
//      NODE_ENV=development node check.mjs   development client vs out/rust-dev
//
// In development mode the check is stricter about the client's console:
// decoding and rendering rust-rsc output must not log any React warning.

// The rust-rsc client registry installs the globals the Flight client needs,
// so it must load first: this also tests the npm package.
import { registerClientComponents } from '../packages/rust-rsc/dist/registry.js';
import { createElement as h, use, Component } from 'react';
import { readFileSync, readdirSync } from 'node:fs';

const { createFromReadableStream } = await import('react-server-dom-webpack/client.browser');
const { prerender } = await import('react-dom/static.edge');

function VenueCard({ name, n, ok, tags, meta, children }) {
  return h('article', { className: 'card' },
    h('h3', null, name),
    n !== undefined && h('span', null, `n=${n} ok=${ok} tags=${(tags ?? []).join('|')}`),
    meta && h('small', null, `${meta.city} ${meta.rating}`),
    children);
}

function Stars({ value, max, min }) {
  return h('span', { className: 'stars' }, `value=${value} max=${max} min=${Object.is(min, -0) ? '-0' : min}`);
}

registerClientComponents({ VenueCard, Stars });

// Exact byte-for-byte parity is expected for these cases. The others differ
// on purpose: rust-rsc adds fields to error rows for React's dev client, and
// sends long strings as JSON rather than `T` text rows.
const EXACT = new Set([
  'simple', 'client-cards', 'keyed-list', 'suspense', 'suspense-order', 'nested', 'fragment',
  'special-values', 'text-escaping', 'client-children',
]);

class Boundary extends Component {
  state = { error: null };
  static getDerivedStateFromError(error) { return { error }; }
  render() {
    return this.state.error
      ? h('p', { 'data-error': this.state.error.digest ?? '' }, 'error boundary')
      : this.props.children;
  }
}

function streamOf(text) {
  return new ReadableStream({
    start(controller) {
      // Feed row by row, like a network stream.
      for (const row of text.split(/(?<=\n)/)) controller.enqueue(new TextEncoder().encode(row));
      controller.close();
    },
  });
}

async function toHtml(payload, { captureWarnings = false } = {}) {
  const warnings = [];
  const original = { error: console.error, warn: console.warn };
  const quiet = (...args) => warnings.push(args.map(String).join(' ').split('\n')[0]);
  console.error = console.warn = quiet;
  try {
    const tree = createFromReadableStream(streamOf(payload));
    function Root() { return use(tree); }
    const errors = [];
    const { prelude } = await prerender(h(Boundary, null, h(Root)), {
      onError(error) { errors.push(error?.digest ?? String(error)); },
    });
    // Error details differ by design (message, stack); compare the markup only.
    const html = (await new Response(prelude).text()).replace(/<template[^]*?<\/template>/g, '<template/>');
    return { html, errors, warnings: captureWarnings ? warnings : [] };
  } finally {
    Object.assign(console, original);
  }
}

const mode = process.env.NODE_ENV === 'production' ? 'production' : 'development';
const rustDir = new URL(mode === 'production' ? './out/rust/' : './out/rust-dev/', import.meta.url);
const reactDir = new URL('./out/react/', import.meta.url);
const cases = readdirSync(reactDir).filter((f) => f.endsWith('.rsc')).map((f) => f.slice(0, -4)).sort();

let failed = 0;
console.log(`React ${(await import('react')).version} (${mode} client)\n`);
for (const name of cases) {
  const rust = readFileSync(new URL(`${name}.rsc`, rustDir), 'utf8');
  const react = readFileSync(new URL(`${name}.rsc`, reactDir), 'utf8');
  const exact = rust === react;
  const a = await toHtml(rust, { captureWarnings: true });
  const b = await toHtml(react);
  const sameHtml = a.html === b.html;
  // React's production server writes error rows its own development client
  // can't read, so in development we only require our digest to arrive.
  const sameErrors =
    mode === 'production'
      ? JSON.stringify(a.errors) === JSON.stringify(b.errors)
      : a.errors.every((e) => e === 'my-digest');
  const exactRequired = mode === 'production' && EXACT.has(name);
  const ok = sameHtml && sameErrors && a.warnings.length === 0 && (exact || !exactRequired);
  if (!ok) failed++;
  console.log(
    `${ok ? 'PASS' : 'FAIL'}  ${name.padEnd(16)} html ${sameHtml ? 'same' : 'DIFFERENT'}` +
      `${a.errors.length ? `, error digest ${sameErrors ? 'ok' : 'WRONG'} (${a.errors})` : ''}` +
      `${a.warnings.length ? `, ${a.warnings.length} WARNINGS: ${a.warnings[0]}` : ''}` +
      (mode === 'production'
        ? `, payload ${exact ? 'identical' : exactRequired ? 'DIFFERENT' : 'differs (expected)'}`
        : ''),
  );
  if (!ok) {
    console.log(`  rust  html: ${a.html}\n  react html: ${b.html}`);
    if (!exact) console.log(`  rust  payload: ${JSON.stringify(rust)}\n  react payload: ${JSON.stringify(react)}`);
  }
}
console.log(`\n${cases.length - failed}/${cases.length} cases compatible`);
process.exit(failed ? 1 : 0);
