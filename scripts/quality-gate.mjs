import { readFileSync, realpathSync } from 'node:fs';
import { aggregate } from './quality-votes.mjs';

const metrics = ['tone32', 'edge32', 'tone96', 'edge96'];
const header = ['sample', 'changed', ...['before', 'after'].flatMap(side =>
  metrics.map(metric => side + '_' + metric))].join(',');

function scores(file) {
  const [first, ...rows] = readFileSync(file, 'utf8').replace(/\r?\n$/, '').split(/\r?\n/);
  if (first !== header || rows.length !== 100) throw Error('Expected quality-score header and 100 samples');
  const seen = new Set();
  const groups = { photos: [], fixtures: [] };
  for (const row of rows) {
    const [id, changed, ...fields] = row.split(',');
    if (!/^\d{3}$/.test(id) || +id < 1 || +id > 100 || seen.has(id)) throw Error('Invalid or duplicate sample ' + id);
    seen.add(id);
    if (!['0', '1'].includes(changed) || fields.length !== 8 ||
        fields.some(v => !/^-?\d+(\.\d+)?([eE][+-]?\d+)?$/.test(v) || Math.abs(+v) > 1 + 1e-12)) {
      throw Error('Invalid scores for ' + id);
    }
    const deltas = metrics.map((_, i) => fields[i + 4] - fields[i]);
    if (changed === '0' && deltas.some(d => d !== 0)) throw Error('Inconsistent unchanged sample ' + id);
    const group = +id <= 50 ? groups.photos : groups.fixtures;
    group.push({ id, changed: +changed, deltas });
  }
  return groups;
}

function summarize(rows, name, failures) {
  const meanDelta = {};
  const losses = [];
  for (const [i, metric] of metrics.entries()) {
    const mean = rows.reduce((sum, row) => sum + row.deltas[i], 0) / rows.length;
    meanDelta[metric] = mean;
    if (mean < -0.002 - 1e-12) failures.push(name + ' mean ' + metric);
    for (const { id, deltas } of rows) {
      const delta = deltas[i];
      if (delta < 0) losses.push({ id, metric, delta });
      if (delta < -0.03 - 1e-12) failures.push(name + ' ' + id + ' ' + metric);
    }
  }
  if (name === 'photos' && !rows.some(row => row.changed)) {
    failures.push('No changed reference images');
  }
  losses.sort((a, b) => a.delta - b.delta);
  return { changed: rows.reduce((sum, row) => sum + row.changed, 0), meanDelta, worstLosses: losses.slice(0, 5) };
}

function timing(file) {
  const data = JSON.parse(readFileSync(file, 'utf8'));
  const { browser, target, inputs, dragMs, recipeUpdates, updatesPerSecond, p95FrameMs,
    maxFrameMs, releaseMs, artworkSha256, updates, frameGapsMs } = data;
  const positive = n => Number.isFinite(n) && n > 0;
  if (typeof browser !== 'string' || !browser.trim() || !positive(target) || target <= 0.2 ||
      !Number.isInteger(inputs) || inputs < 2 || typeof artworkSha256 !== 'string' ||
      !/^[a-f0-9]{64}$/.test(artworkSha256) ||
      ![dragMs, updatesPerSecond, p95FrameMs, maxFrameMs, releaseMs].every(positive) ||
      !Array.isArray(updates) || !updates.length || updates.length !== recipeUpdates ||
      updates.some((n, i) => !Number.isFinite(n) || n < 0 || n > dragMs || n < updates[i - 1]) ||
      !Array.isArray(frameGapsMs) || !frameGapsMs.length ||
      frameGapsMs.some(n => !Number.isFinite(n) || n < 0)) throw Error('Invalid slider evidence in ' + file);
  const sorted = frameGapsMs.sort((a, b) => a - b);
  if (sorted[Math.ceil(sorted.length * 0.95) - 1] !== p95FrameMs || sorted.at(-1) !== maxFrameMs ||
      recipeUpdates * 1000 / dragMs !== updatesPerSecond) throw Error('Inconsistent slider evidence in ' + file);
  return { browser, target, dragMs, p95FrameMs, maxFrameMs, releaseMs, updatesPerSecond };
}

function gate([csv, base, candidate, reportId, ...files]) {
  if (!candidate || (reportId && !files.length)) {
    throw Error('Usage: node scripts/quality-gate.mjs SCORES.csv BEFORE.json AFTER.json [REPORT_ID RATINGS.json ...]');
  }
  const groups = scores(csv);
  const failures = [];
  const photos = summarize(groups.photos, 'photos', failures);
  const fixtures = summarize(groups.fixtures, 'fixtures', failures);
  if (realpathSync(base) === realpathSync(candidate)) throw Error('Expected two slider runs');
  const before = timing(base);
  const after = timing(candidate);
  if (before.browser !== after.browser || before.target !== after.target) throw Error('Slider browser or target mismatch');
  for (const key of ['dragMs', 'p95FrameMs', 'maxFrameMs', 'releaseMs']) {
    if (after[key] > before[key] * 1.2 + 1000 / 60) failures.push('Slider ' + key);
  }
  if (after.updatesPerSecond < before.updatesPerSecond * 0.8) failures.push('Slider updatesPerSecond');

  let visual = { status: 'awaiting visual review', images: 0 };
  if (files.length) {
    const votes = aggregate(files);
    if (votes.reportId !== reportId) throw Error('Unexpected ratings report ID');
    const images = Object.values(votes.byImage);
    visual.images = images.length;
    visual.winningImages = images.filter(({ after, before, tie }) => after > before + tie).length;
    visual.total = votes.total;
    visual.reportId = reportId;
    if (visual.images >= 10) {
      visual.status = visual.winningImages > visual.images / 2 ? 'pass' : 'no preference gain';
      if (visual.status !== 'pass') failures.push(visual.status);
    }
  }
  const status = failures.length ? 'failed' : visual.status;
  return { status, failures, photos, fixtures, slider: { before, after }, visual };
}

try {
  const result = gate(process.argv.slice(2));
  console.log(JSON.stringify(result, null, 2));
  process.exitCode = result.failures.length ? 1 : result.status === 'pass' ? 0 : 3;
} catch (error) {
  console.error('Invalid evidence: ' + error.message);
  process.exitCode = 2;
}
