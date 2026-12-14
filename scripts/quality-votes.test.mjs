import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const cli = fileURLToPath(new URL('./quality-votes.mjs', import.meta.url));
const vote = { id: '001', choice: 'tie', criterion: 'tone', scale: 'fit' };
const session = {
  version: 1, reportId: 'test-build-pair', sessionId: randomUUID(), roundSize: 10, votes: [vote],
};

function run(t, ...inputs) {
  const dir = mkdtempSync(join(tmpdir(), 'quality-votes-'));
  t.after(() => rmSync(dir, { recursive: true }));
  const files = inputs.map((data, i) => {
    const path = join(dir, i + '.json');
    writeFileSync(path, JSON.stringify(data));
    return path;
  });
  return spawnSync(process.execPath, [cli, ...files], { encoding: 'utf8' });
}

test('combines partial rounds, retaining ties for both criterion and image', t => {
  const result = run(t, session, {
    ...session, sessionId: randomUUID(), roundSize: 50,
    votes: [
      { ...vote, choice: 'before', criterion: 'texture', scale: '96' },
      { ...vote, choice: 'after', id: '050', scale: '32' },
    ],
  });
  assert.equal(result.status, 0, result.stderr);
  const summary = JSON.parse(result.stdout);
  assert.equal(summary.sessions, 2);
  assert.equal(summary.reportId, session.reportId);
  assert.deepEqual(summary.total, { before: 1, tie: 1, after: 1 });
  assert.deepEqual(summary.byScale[32], { before: 0, tie: 0, after: 1 });
  assert.deepEqual(summary.byScale[96], { before: 1, tie: 0, after: 0 });
  assert.deepEqual(summary.byCriterion.tone, { before: 0, tie: 1, after: 1 });
  assert.deepEqual(summary.byImage['001'], { before: 1, tie: 1, after: 0 });
  assert.deepEqual(summary.byImage['050'], { before: 0, tie: 0, after: 1 });
});

test('accepts all 50 distinct references', t => {
  const votes = Array.from({length: 50}, (_, i) => ({ ...vote, id: String(i + 1).padStart(3, '0') }));
  const result = run(t, { ...session, roundSize: 50, votes });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(JSON.parse(result.stdout).total.tie, 50);
});

for (const [name, patch, reason] of [
  ['another save from the same session', { sessionId: session.sessionId }, /duplicate session/],
  ['a different build pair', { reportId: 'other' }, /mismatched report/],
  ['missing report', { reportId: undefined }, /invalid report/],
  ['missing session', { sessionId: undefined }, /invalid session/],
  ['unknown schema', { version: 2 }, /version/],
  ['empty round', { votes: [] }, /vote count/],
  ['oversized round', { votes: Array(11).fill(vote) }, /vote count/],
  ['duplicate pair', { votes: [vote, vote] }, /duplicate image/],
  ['synthetic case', { votes: [{ ...vote, id: '051' }] }, /image ID/],
  ['unknown preference', { votes: [{ ...vote, choice: 'left' }] }, /choice/],
  ['unknown reason', { votes: [{ ...vote, criterion: 'other' }] }, /criterion/],
  ['unknown scale', { votes: [{ ...vote, scale: 32 }] }, /scale/],
]) {
  test('rejects ' + name + ' without publishing partial totals', t => {
    const result = run(t, session, { ...session, sessionId: randomUUID(), ...patch });
    assert.equal(result.status, 1);
    assert.match(result.stderr, reason);
    assert.equal(result.stdout, '');
  });
}
