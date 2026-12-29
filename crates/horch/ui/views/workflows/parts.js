import { colorClass } from '../../format.js';

const STRENGTHS = ['strong', 'weak', 'none'];
const CLASSES = ['gating', 'informational'];
const NO_COLOR = 'cv-plain';

export const EMPTY_PARTS = Object.freeze({ skills: [], teammates: [] });

export const skillOf = (parts, id) => parts.skills.find(skill => skill.id === id);
const categoriesOf = parts => [...new Set(parts.skills.map(skill => skill.category).filter(Boolean))];
export const categoryOf = (parts, id) => skillOf(parts, id)?.category;
export function skillColor(parts, id) {
  const category = categoryOf(parts, id);
  return category ? colorClass(category, categoriesOf(parts)) : NO_COLOR;
}

const byLink = (a, b) =>
  STRENGTHS.indexOf(a.strength) - STRENGTHS.indexOf(b.strength) || CLASSES.indexOf(a.class) - CLASSES.indexOf(b.class)
  || (b.load_rate ?? 0) - (a.load_rate ?? 0) || a.teammate.localeCompare(b.teammate);
const rankedTeammates = detail => detail?.teammates.toSorted(byLink).map(link => link.teammate) ?? [];

const isIn = names => name => names.includes(name);
const isOutside = names => name => !names.includes(name);
export function linkedTeammates(parts, known, skill) {
  const listed = skillOf(parts, skill)?.teammates ?? [];
  const ranked = rankedTeammates(known.get(skill)).filter(isIn(listed));
  return [...ranked, ...listed.filter(isOutside(ranked)).sort()];
}

export const otherTeammates = (parts, linked) => parts.teammates.map(teammate => teammate.id).filter(id => !linked.includes(id)).sort();
export const skillsOfTeammate = (parts, name) => parts.skills.filter(skill => skill.teammates.includes(name));
