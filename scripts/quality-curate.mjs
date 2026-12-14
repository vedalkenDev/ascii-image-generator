import { createHash, randomInt, randomUUID } from 'node:crypto';
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const readJson = path => JSON.parse(readFileSync(path, 'utf8'));
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const image = (dir, pair, side) => join(dir, pair + '-' + side + '.png');

function prepare(before, after, dir, beforeBuild, afterBuild) {
  if (beforeBuild === afterBuild) throw Error('Use distinct build IDs');
  const sources = readJson(new URL('./quality-sources.json', import.meta.url));
  const cases = [1, 43, 9, 11, 21, 33, 14, 23, 24, 45];
  // Leave the portrait first.
  for (let i = cases.length - 1; i > 1; i--) {
    const j = randomInt(1, i + 1);
    [cases[i], cases[j]] = [cases[j], cases[i]];
  }

  const pairs = {};
  const fingerprints = [];
  const copies = [];
  for (const [index, number] of cases.entries()) {
    const id = String(number).padStart(3, '0');
    const pair = String(index + 1).padStart(2, '0');
    const source = readFileSync(join(before, 'source-' + id + '.png'));
    if (!source.equals(readFileSync(join(after, 'source-' + id + '.png')))) {
      throw Error('Mismatched source ' + id);
    }
    const renders = {
      before: readFileSync(join(before, 'render-' + id + '.png')),
      after: readFileSync(join(after, 'render-' + id + '.png')),
    };
    const { file, sha256 } = sources[number - 1];
    const hashes = { before: hash(renders.before), after: hash(renders.after) };
    fingerprints.push([id, sha256, hash(source), hashes.before, hashes.after]);
    const [A, B] = randomInt(2) ? ['before', 'after'] : ['after', 'before'];
    pairs[pair] = { id, file, A, B, hashes };
    copies.push([image(dir, pair, 'A'), renders[A]], [image(dir, pair, 'B'), renders[B]]);
  }

  const reportId = hash(JSON.stringify([beforeBuild, afterBuild, fingerprints.sort()]));
  const sessionId = randomUUID();
  mkdirSync(dir);
  for (const [path, bytes] of copies) writeFileSync(path, bytes);
  writeFileSync(join(dir, 'mapping.json'), JSON.stringify({
    beforeBuild, afterBuild, reportId, sessionId, pairs,
  }, null, 2));
  console.log('Prepared 10 pairs in ' + dir);
}

function vote(dir, pair, side, criterion = 'overall') {
  if (!['A', 'B', 'tie'].includes(side)) throw Error('Choose A, B or tie');
  if (!['overall', 'silhouette', 'tone', 'texture', 'recognisability'].includes(criterion)) {
    throw Error('Invalid criterion');
  }
  const { reportId, sessionId, pairs } = readJson(join(dir, 'mapping.json'));
  if (!Object.hasOwn(pairs, pair)) throw Error('Choose pair 01 through 10');
  const entry = pairs[pair];
  for (const label of ['A', 'B']) {
    if (hash(readFileSync(image(dir, pair, label))) !== entry.hashes[entry[label]]) {
      throw Error('Pair changed since preparation');
    }
  }
  const path = join(dir, 'ratings.json');
  let session;
  try {
    session = readJson(path);
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    session = { version: 1, reportId, sessionId, roundSize: 10, votes: [] };
  }
  if (session.reportId !== reportId || session.sessionId !== sessionId) {
    throw Error('Ratings belong to another round');
  }
  if (session.votes.some(v => v.id === entry.id)) throw Error('Pair already rated');
  const choice = side === 'tie' ? side : entry[side];
  session.votes.push({ id: entry.id, choice, criterion, scale: 'fit' });
  writeFileSync(path + '.tmp', JSON.stringify(session, null, 2), { flag: 'wx' });
  renameSync(path + '.tmp', path);
  console.log('Recorded pair ' + pair + ' (' + session.votes.length + '/10)');
}

const [command, ...args] = process.argv.slice(2);
try {
  if (command === 'prepare' && args.length === 5) prepare(...args);
  else if (command === 'vote' && [3, 4].includes(args.length)) vote(...args);
  else throw Error('Usage: prepare BEFORE AFTER NEW_DIR BEFORE_BUILD AFTER_BUILD\n' +
    '       vote DIR PAIR A|B|tie [CRITERION]');
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
