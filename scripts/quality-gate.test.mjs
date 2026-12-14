import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const cli = fileURLToPath(new URL('./quality-gate.mjs', import.meta.url));
const header = 'sample,changed,before_tone32,before_edge32,before_tone96,before_edge96,after_tone32,after_edge32,after_tone96,after_edge96';
const slider = {
  browser: 'test', target: 0.3, inputs: 100, dragMs: 2000, recipeUpdates: 2,
  updatesPerSecond: 1, p95FrameMs: 17, maxFrameMs: 17, releaseMs: 20,
  artworkSha256: 'a'.repeat(64), updates: [50, 500], frameGapsMs: [16, 17],
};
const id = i => String(i + 1).padStart(3, '0');
const ratings = {
  version: 1, sessionId: randomUUID(), reportId: 'unit-test', roundSize: 10,
  votes: Array.from({ length: 10 }, (_, i) => ({ id: id(i), choice: 'after', criterion: 'overall', scale: 'fit' })),
};

function run(t, { edit, after, sessions = [] } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'quality-gate-'));
  t.after(() => rmSync(dir, { recursive: true }));
  const rows = Array.from({ length: 100 }, (_, i) => [id(i), 1, 0.5, 0, 0, 0, i < 50 ? 0.51 : 0.6, 0, 0, 0]);
  edit?.(rows);
  writeFileSync(join(dir, 'scores'), [header, ...rows, ''].join('\r\n'));
  const args = [cli, 'scores', 'base', 'candidate'];
  writeFileSync(join(dir, 'base'), JSON.stringify(slider));
  writeFileSync(join(dir, 'candidate'), JSON.stringify({ ...slider, ...after }));
  if (sessions.length) args.push('unit-test');
  sessions.forEach((session, i) => {
    writeFileSync(join(dir, String(i)), JSON.stringify(session));
    args.push(String(i));
  });
  const result = spawnSync(process.execPath, args, { cwd: dir, encoding: 'utf8' });
  return { code: result.status, report: result.stdout && JSON.parse(result.stdout), error: result.stderr };
}

test('requires ten distinct reviewed images and a preference gain', t => {
  assert.equal(run(t).code, 3);
  assert.equal(run(t, { sessions: [{ ...ratings, votes: ratings.votes.slice(0, 9) }] }).code, 3);
  const pass = run(t, { sessions: [ratings] });
  assert.equal(pass.code, 0, pass.error);
  assert.equal(pass.report.visual.images, 10);
  const ties = ratings.votes.map(v => ({ ...v, choice: 'tie' }));
  assert.equal(run(t, { sessions: [{ ...ratings, votes: ties }] }).code, 1);
});

test('a visible improvement must extend beyond one favourite image', t => {
  const round = count => ({ ...ratings, votes: ratings.votes.map((v, i) =>
    i < count ? v : { ...v, choice: 'tie' }) });
  assert.equal(run(t, { sessions: [round(1)] }).code, 1);
  assert.equal(run(t, { sessions: [round(5)] }).code, 1);
  assert.equal(run(t, { sessions: [round(6)] }).code, 0);
  const repeat = { ...ratings, sessionId: randomUUID(), votes: ratings.votes.slice(0, 1) };
  assert.equal(run(t, { sessions: [round(5), repeat] }).code, 1);
});

test('rejects incomplete, invalid or unrelated evidence', t => {
  for (const edit of [
    rows => rows.pop(),
    rows => rows[0] = rows[1],
    rows => rows[0][6] = 'NaN',
    rows => rows[0][6] = '',
    rows => rows[0][6] = 1.1,
    rows => rows[0][1] = 0,
  ]) assert.equal(run(t, { edit }).code, 2);
  for (const after of [{ browser: 'other' }, { target: 0.4 }, { releaseMs: null }, { p95FrameMs: 1 }, { updates: [] }]) {
    assert.equal(run(t, { after }).code, 2);
  }
  assert.equal(run(t, { sessions: [ratings, ratings] }).code, 2);
  assert.equal(run(t, { sessions: [{ ...ratings, reportId: 'other' }] }).code, 2);
});

test('neutral fidelity needs a visual win and fixture gains cannot hide unchanged photos or losses', t => {
  const flat = run(t, { edit: rows => rows.slice(0, 50).forEach(row => row[6] = 0.5) });
  assert.equal(flat.code, 3);
  const unchanged = run(t, { sessions: [ratings], edit: rows => rows.slice(0, 50).forEach(row => {
    row[6] = 0.5;
    row[1] = 0;
  }) });
  assert.equal(unchanged.code, 1);
  assert.equal(run(t, { sessions: [ratings], edit: rows => rows.slice(0, 50).forEach(row => row[6] = 0.5) }).code, 0);
  assert.equal(flat.report.photos.meanDelta.tone32, 0);
  assert.ok(flat.report.fixtures.meanDelta.tone32 > 0);
  const loss = run(t, { edit: rows => rows.slice(0, 50).forEach(row => row[7] = -0.003) });
  assert.equal(loss.code, 1);
  assert.ok(loss.report.failures.includes('photos mean edge32'));
});

test('reports isolated losses and slider regressions before review', t => {
  const result = run(t, { edit: rows => rows[99][9] = -0.04, after: { releaseMs: 60 } });
  assert.equal(result.code, 1);
  assert.equal(result.report.fixtures.worstLosses[0].id, '100');
  assert.deepEqual(result.report.failures, ['fixtures 100 edge96', 'Slider releaseMs']);
  assert.equal(result.report.visual.status, 'awaiting visual review');
});

test('bench rejects unsupported widths before launching Chromium', () => {
  const bench = fileURLToPath(new URL('./quality-bench.cjs', import.meta.url));
  const result = spawnSync(process.execPath, [bench, 'dist', 'inputs', 'out', '80'], { encoding: 'utf8' });
  assert.equal(result.status, 1);
  assert.match(result.stderr, /60\|112/);
});
