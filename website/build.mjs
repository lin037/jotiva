import { build } from 'vite';
import { cp, mkdir, readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { render } from './page.mjs';
import { renderFilm } from './watch.mjs';

process.chdir(fileURLToPath(new URL('.', import.meta.url)));
const read = (file) => readFile(file, 'utf8');
const json = async (file) => JSON.parse(await read(file));
const version = (await json('../node_modules/@jot-md/editor/package.json')).version;
const desktop = await json('../package.json');
if (version !== desktop.dependencies['@jot-md/editor']) throw Error('Reinstall the desktop lockfile before building the website.');
const date = '2026-12-12';
const first = await json('data/first-edit-' + date + '.json');
const tables = await json('data/static-tables-' + date + '.json');
const { environment, tabSoak: soak } = await json('data/webkit-' + date + '.json');
const rows = first.scenarios.find((s) => s.name === 'first-edit').measurements;
function median(values) {
  const a = values.slice().sort((a, b) => a - b);
  if (!a.length || !a.every(Number.isFinite)) throw Error('Invalid benchmark values');
  return (a[Math.floor((a.length - 1) / 2)] + a[Math.floor(a.length / 2)]) / 2;
}
if (rows.length !== 5 || first.input.bytes !== 1048985 || soak.checks.length !== 11 || !soak.checks.every((c) => c.section === 1154))
  throw Error('Update the benchmark description');
const stats = {
  date,
  values: ['visibleMs', 'inputVisibleMs', 'savedMs'].map((k) => median(rows.map((r) => r[k])).toFixed(1)),
  layout: median(tables.after.measurements.map((r) => r.layoutMs)).toFixed(2),
  repeat: median(tables.repeat.measurements.map((r) => r.layoutMs)).toFixed(2),
  switchLong: median(soak.samplesMs[1]).toFixed(1),
  switchEditor: environment.editor,
};
await build({
  configFile: false,
  root: process.cwd(),
  publicDir: false,
  base: './',
  worker: { format: 'es' },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
    assetsInlineLimit: 0,
    rollupOptions: {
      input: 'site.js',
      output: { entryFileNames: 'runtime.js', assetFileNames: 'runtime/[name]-[hash][extname]' },
    },
    license: { fileName: 'licenses.txt' },
  },
});
await mkdir('dist/en', { recursive: true });
await cp('data', 'dist/data', { recursive: true });
await cp('site.css', 'dist/site.css');
await cp('watch.css', 'dist/watch.css');
for (const name of [
  'lake.webp',
  'jot.svg',
  'map.png',
  'pdf-sheet.png',
  'long-sheet.png',
  'en-map.png',
  'en-pdf-sheet.png',
  'en-long-sheet.png',
]) {
  await cp('assets/' + name, 'dist/assets/' + name);
}
const prefix = '../node_modules/@jot-md/editor/';
await cp(prefix + 'dist/wasm/COPYRIGHT-library.html', 'dist/rust-notices.html');
const notices = await Promise.all(
  [
    'dist/licenses.txt',
    prefix + 'THIRD-PARTY-NOTICES.txt',
    '../LICENSE',
    '../node_modules/mermaid/LICENSE',
    '../node_modules/@mermaid-js/layout-elk/LICENSE',
  ].map(read),
);
await writeFile('dist/licenses.txt', notices.join('\n\n'));
for (const en of [false, true]) {
  const site = en ? 'dist/en' : 'dist';
  await writeFile(site + '/index.html', render({ en, stats, version, release: desktop.version, icons: await read('icons.svg') }));
  for (const portrait of [false, true]) {
    const name = 'jotiva' + (portrait ? '-portrait' : '') + (en ? '-en' : '') + '.mp4';
    const source = portrait ? '../docs/assets/films/' : 'assets/';
    const dir = site + (portrait ? '/watch/portrait' : '/watch');
    await cp(source + name, 'dist/assets/' + name);
    await mkdir(dir, { recursive: true });
    await writeFile(dir + '/index.html', renderFilm({ en, portrait, name }));
  }
}
