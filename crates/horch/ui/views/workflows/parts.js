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

const nameOf = entry => entry.name;
const fieldsByParts = new WeakMap();
const teammateFields = ({ teammates, category }) => teammates.map(name => ({ name, category }));
function readFields(parts) {
  const fields = Object.groupBy(parts.skills.flatMap(teammateFields), nameOf);
  fieldsByParts.set(parts, fields);
  return fields;
}
const fieldsOf = parts => fieldsByParts.get(parts) ?? readFields(parts);

const NO_LINK = { link_type: '', strength: 'none', class: 'informational', load_rate: 0 };
const isOf = name => link => link.teammate === name;
const linkOf = (detail, name) => detail?.teammates.find(isOf(name)) ?? NO_LINK;
const isIn = category => entry => entry.category === category;
function fieldFit(fields, category) {
  const inField = fields.filter(isIn(category)).length;
  return { inField, share: inField / fields.length };
}
const candidate = (parts, detail, { category }) => name => ({ ...linkOf(detail, name), ...fieldFit(fieldsOf(parts)[name], category), name });
const expects = link => Number(link.link_type === 'expects');
const byFit = (a, b) =>
  expects(b) - expects(a) || STRENGTHS.indexOf(a.strength) - STRENGTHS.indexOf(b.strength) || b.share - a.share || b.inField - a.inField
  || CLASSES.indexOf(a.class) - CLASSES.indexOf(b.class) || (b.load_rate ?? 0) - (a.load_rate ?? 0) || a.name.localeCompare(b.name);

export function linkedTeammates(parts, known, id) {
  const skill = skillOf(parts, id);
  return skill ? skill.teammates.map(candidate(parts, known.get(id), skill)).sort(byFit).map(nameOf) : [];
}

export const otherTeammates = (parts, linked) => parts.teammates.map(teammate => teammate.id).filter(id => !linked.includes(id)).sort();
export const skillsOfTeammate = (parts, name) => parts.skills.filter(skill => skill.teammates.includes(name));
