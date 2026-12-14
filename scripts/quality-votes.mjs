import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';

const criteria = ['overall', 'silhouette', 'tone', 'texture', 'recognisability'];
const counts = () => ({ before: 0, tie: 0, after: 0 });

function validate(session) {
  if (session?.version !== 1) throw Error('unsupported ratings version');
  const { reportId, sessionId, roundSize, votes } = session;
  if (typeof reportId !== 'string' || !/^[a-zA-Z0-9][a-zA-Z0-9._:-]{0,159}$/.test(reportId)) {
    throw Error('invalid report ID');
  }
  if (typeof sessionId !== 'string' || !/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(sessionId)) {
    throw Error('invalid session ID');
  }
  if (![10, 50].includes(roundSize) || !Array.isArray(votes) || !votes.length || votes.length > roundSize) {
    throw Error('invalid round size or vote count');
  }
  const seen = new Set();
  for (const vote of votes) {
    if (typeof vote?.id !== 'string' || !/^0(0[1-9]|[1-4]\d|50)$/.test(vote.id)) throw Error('invalid image ID');
    if (seen.has(vote.id)) throw Error('duplicate image ' + vote.id);
    seen.add(vote.id);
    if (!['before', 'tie', 'after'].includes(vote.choice)) throw Error('invalid choice');
    if (!criteria.includes(vote.criterion)) throw Error('invalid criterion');
    if (!['fit', '96', '32'].includes(vote.scale)) throw Error('invalid scale');
  }
}

export function aggregate(files) {
  if (!files.length) throw Error('Usage: node scripts/quality-votes.mjs ratings.json [more.json ...]');
  const sessions = new Set();
  const total = counts();
  const byCriterion = Object.fromEntries(criteria.map(key => [key, counts()]));
  const byImage = {};
  const byScale = { fit: counts(), 96: counts(), 32: counts() };
  let reportId;
  for (const file of files) {
    try {
      const session = JSON.parse(readFileSync(file, 'utf8'));
      validate(session);
      reportId ??= session.reportId;
      if (session.reportId !== reportId) throw Error('mismatched report ID');
      if (sessions.has(session.sessionId)) throw Error('duplicate session');
      sessions.add(session.sessionId);
      for (const { id, choice, criterion, scale } of session.votes) {
        total[choice]++;
        byScale[scale][choice]++;
        byCriterion[criterion][choice]++;
        byImage[id] ??= counts();
        byImage[id][choice]++;
      }
    } catch (error) {
      throw Error(file + ': ' + error.message);
    }
  }
  return { reportId, sessions: sessions.size, total, byCriterion, byScale, byImage };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    console.log(JSON.stringify(aggregate(process.argv.slice(2)), null, 2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
