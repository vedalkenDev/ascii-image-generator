import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

function run(script, args, status = 0) {
  const path = fileURLToPath(new URL(script, import.meta.url));
  const result = spawnSync(process.execPath, [path, ...args], { encoding: 'utf8' });
  assert.equal(result.status, status, result.stderr);
  return status ? result.stderr : result.stdout;
}

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'curate-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const before = join(root, 'before');
  const after = join(root, 'after');
  const dir = join(root, 'round');
  for (const folder of [before, after]) {
    mkdirSync(folder);
    for (const id of ['001', '009', '011', '014', '021', '023', '024', '033', '043', '045']) {
      writeFileSync(join(folder, 'source-' + id + '.png'), id);
      writeFileSync(join(folder, 'render-' + id + '.png'), folder + id);
    }
  }
  const prepare = (out = dir, status) =>
    run('./quality-curate.mjs', ['prepare', before, after, out, 'base', 'candidate'], status);
  const vote = (...args) => run('./quality-curate.mjs', ['vote', dir, ...args]);
  return { before, after, dir, prepare, vote };
}

const mapping = dir => JSON.parse(readFileSync(join(dir, 'mapping.json')));

test('copies opaque pairs once and exports only explicit decisions', t => {
  const { before, after, dir, prepare, vote } = fixture(t);
  prepare();
  const saved = mapping(dir);
  assert.equal(saved.pairs['01'].id, '001');
  assert.equal(Object.keys(saved.pairs).length, 10);
  assert.equal(readdirSync(dir).length, 21);
  for (const [pair, entry] of Object.entries(saved.pairs)) {
    assert.notEqual(entry.A, entry.B);
    for (const side of ['A', 'B']) {
      const original = join({ before, after }[entry[side]], 'render-' + entry.id + '.png');
      assert.deepEqual(readFileSync(join(dir, pair + '-' + side + '.png')), readFileSync(original));
    }
  }
  assert.match(prepare(dir, 1), /EEXIST/);
  vote('01', 'A');
  vote('02', 'B', 'tone');
  vote('03', 'tie');
  for (const args of [['01', 'B'], ['04', 'after'], ['11', 'A'], ['04', 'A', 'other']]) {
    run('./quality-curate.mjs', ['vote', dir, ...args], 1);
  }
  assert.deepEqual(mapping(dir), saved);
  const result = JSON.parse(run('./quality-votes.mjs', [join(dir, 'ratings.json')]));
  assert.equal(result.byImage['001'][saved.pairs['01'].A], 1);
  assert.equal(result.byCriterion.tone[saved.pairs['02'].B], 1);
  assert.equal(result.total.tie, 1);
  assert.equal(Object.keys(result.byImage).length, 3);
});

test('binds each round to its builds and exact images', t => {
  const { after, dir, prepare, vote } = fixture(t);
  prepare();
  vote('01', 'tie');
  prepare(dir + '2');
  assert.equal(mapping(dir).reportId, mapping(dir + '2').reportId);
  assert.notEqual(mapping(dir).sessionId, mapping(dir + '2').sessionId);
  writeFileSync(join(after, 'render-001.png'), 'changed');
  prepare(dir + '3');
  assert.notEqual(mapping(dir).reportId, mapping(dir + '3').reportId);
  writeFileSync(join(dir + '3', 'ratings.json'), readFileSync(join(dir, 'ratings.json')));
  assert.match(run('./quality-curate.mjs', ['vote', dir + '3', '02', 'A'], 1), /another round/);
  writeFileSync(join(dir, '02-B.png'), 'changed');
  assert.match(run('./quality-curate.mjs', ['vote', dir, '02', 'tie'], 1), /changed/);
  writeFileSync(join(after, 'source-001.png'), 'changed');
  assert.match(prepare(dir + '4', 1), /Mismatched source/);
});
