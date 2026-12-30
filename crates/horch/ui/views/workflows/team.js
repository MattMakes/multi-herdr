import { isOwn } from './runs-on.js';

export const MOST_MEMBERS = 12;
const FIRST_COUNT = 3;
const FIRST_TEAMMATE = 'researcher';
const COMBINER = 'technical-writer';

export const WAYS = {
  split: { title: 'Split the goal', does: 'Splits the goal', text: 'One task for each member. No file is in 2 tasks.', icon: 'split' },
  same: { title: 'Same task, several answers', does: 'Same task, several answers', text: 'Each member works alone. Then the answers are compared.', icon: 'same' },
  together: { title: 'Work together', does: 'Works together', text: 'Each member has a part. They write to each other and share 1 notes file.', icon: 'together' }
};

const mostOf = member => Math.max(member.count, member.up_to ?? 0);
const sum = (total, number) => total + number;
export const low = team => team.members.map(member => member.count).reduce(sum, 0);
export const high = team => team.members.map(mostOf).reduce(sum, 0);
const span = (from, to) => from === to ? `${from}` : `${from} to ${to}`;
const counted = (from, to, word) => `${span(from, to)} ${word}${to === 1 ? '' : 's'}`;
export const sizeText = team => counted(low(team), high(team), 'member');
export const countText = member => span(member.count, mostOf(member));
export const reportText = team => team.combine ? 'Report' : counted(low(team), high(team), 'report');

const PLANNERS = {
  orchestrator: () => 'Planned by the orchestrator', nobody: () => 'Nobody plans', lead: ({ teammate }) => `Planned by ${teammate || 'a lead'}, the lead`
};
export const planText = ({ planner }) => PLANNERS[planner.by](planner);

const extraWorkers = team => Number(team.planner.by === 'lead') + Number(Boolean(team.combine));
export function workersText(team) {
  const extra = extraWorkers(team);
  const parts = [sizeText(team), ...team.planner.by === 'lead' ? ['1 lead'] : [], ...team.combine ? ['1 that combines'] : []];
  return `${counted(low(team) + extra, high(team) + extra, 'worker')}${extra ? `: ${parts.join(', ')}` : ''}.`;
}

const FULL_CREW = member => (_, index) => ({ index, isMaybe: index >= member.count });
export const crewOf = team => team.members.flatMap((member, role) => Array.from({ length: mostOf(member) }, FULL_CREW(member)).map(place => ({ ...place, member, role })));

const CLOSED_W = 332;
const CLOSED_FRAME = 192;
const KIND_ROW = 32;
export const closedSize = team => ({ w: CLOSED_W, h: CLOSED_FRAME + KIND_ROW * Math.max(1, team.members.length) });

const MANY = 6;
const WIDTHS = { 2: 500, 3: 692 };
const OPEN_FRAME = 172;
const TEXT_ROW = 24;
const CARD_ROW = 46;
const TALL_ROW = 64;
const ROW_GAP = 8;
const NOTES_ROW = 40;
export const openColumns = team => high(team) > MANY ? 3 : 2;
const cardOrText = isCard => isCard ? CARD_ROW : TEXT_ROW;
const isTall = ({ member, isMaybe }) => isMaybe || isOwn(member.runs_on);
const rowHeight = (crew, columns) => (_, row) => crew.slice(row * columns, (row + 1) * columns).some(isTall) ? TALL_ROW : CARD_ROW;
function crewHeight(crew, columns) {
  const rows = Array.from({ length: Math.ceil(crew.length / columns) }, rowHeight(crew, columns));
  return rows.length ? rows.reduce(sum, 0) + ROW_GAP * (rows.length - 1) : TEXT_ROW;
}
export function openSize(team) {
  const columns = openColumns(team);
  const rows = cardOrText(team.planner.by === 'lead') + crewHeight(crewOf(team), columns) + cardOrText(team.combine);
  return { w: WIDTHS[columns], h: OPEN_FRAME + rows + (team.way === 'together' ? NOTES_ROW : 0) };
}

const withoutRange = member => ({ ...member, up_to: undefined });
const hasRange = member => Boolean(member.up_to);
const unplanned = team => ({ ...team, planner: { by: 'nobody' }, members: team.members.map(withoutRange) });
const fixedNotice = team => team.members.some(hasRange) ? ' The numbers are fixed now, because nobody can choose them.' : '';
const isPlanned = team => team.planner.by !== 'nobody';

const asItIs = team => ({ team, also: '' });
const dropPlanner = team => ({ team: unplanned(team), also: ` Nobody plans now, because each member gets the same task.${fixedNotice(team)}` });
const needPlanner = team => ({ team: { ...team, planner: { by: 'orchestrator' } }, also: ' The orchestrator plans now, because somebody must make the tasks.' });
const FIT_PLANNER = {
  same: team => isPlanned(team) ? dropPlanner(team) : asItIs(team), split: team => isPlanned(team) ? asItIs(team) : needPlanner(team), together: asItIs
};
export function setWay(team, way) {
  const { team: next, also } = FIT_PLANNER[way]({ ...team, way });
  return { team: next, notice: `${WAYS[way].does}.${also}` };
}

const NEW_PLANNERS = { orchestrator: () => ({ by: 'orchestrator' }), nobody: () => ({ by: 'nobody' }), lead: teammate => ({ by: 'lead', teammate }) };
function withoutPlanner(team) {
  const isSplit = team.way === 'split';
  return { team: { ...unplanned(team), way: isSplit ? 'same' : team.way }, notice: `Nobody plans.${isSplit ? ' Each member gets the same task now.' : ''}${fixedNotice(team)}` };
}
function withPlanner(team, by, teammate) {
  const next = { ...team, planner: NEW_PLANNERS[by](teammate), way: team.way === 'same' ? 'split' : team.way };
  return { team: next, notice: `${planText(next)}.${team.way === 'same' ? ' The members split the goal now.' : ''}` };
}
export const setPlanner = (team, by, teammate) => by === 'nobody' ? withoutPlanner(team) : withPlanner(team, by, teammate);

const patchMember = (team, role, patch) => ({ ...team, members: team.members.map((member, index) => index === role ? { ...member, ...patch(member) } : member) });
const rangeAbove = (count, upTo) => upTo > count ? upTo : undefined;
export const changeCount = (team, role, by) => patchMember(team, role, member => {
  const count = Math.max(1, member.count + by);
  return 'up_to' in member ? { count, up_to: rangeAbove(count, member.up_to) } : { count };
});
export const setRange = (team, role, upTo) => patchMember(team, role, ({ count }) => ({ up_to: rangeAbove(count, upTo) }));
export const dropMember = (team, role) => ({ ...team, members: team.members.toSpliced(role, 1) });
const isTakenBy = name => member => member.teammate === name;
const isFreeIn = team => name => !team.members.some(isTakenBy(name));
export const addMember = (team, names) => ({ ...team, members: [...team.members, { teammate: names.find(isFreeIn(team)) ?? '', count: 1 }] });
export const setAtLeast = (team, number) => ({ ...team, at_least: number || undefined });
export const setCombine = (team, teammate) => ({ ...team, combine: teammate ? { teammate } : undefined });

const known = (parts, name) => parts.teammates.some(({ id }) => id === name) ? name : '';
export const combinerFor = (parts, team) => known(parts, COMBINER) || team.members[0]?.teammate || parts.teammates[0]?.id;

const membersLike = ({ teammate, skill, skills }) => [{ teammate, count: FIRST_COUNT, skills: skills ?? [skill] }];
const firstMembers = parts => [{ teammate: known(parts, FIRST_TEAMMATE) || parts.teammates[0]?.id || '', count: FIRST_COUNT }];
const EMPTY = { goal: '', way: 'split' };
export const newTeam = (step, parts) => step?.teammate
  ? { ...EMPTY, planner: { by: 'lead', teammate: step.teammate }, members: membersLike(step) }
  : { ...EMPTY, planner: { by: 'orchestrator' }, members: firstMembers(parts) };
