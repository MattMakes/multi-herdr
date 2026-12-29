import { title } from '../../format.js';

const RELATED = new Set(['composes_with', 'specializes']);
const NEEDS = 'depends_on';
const INSTEAD = 'similar_to';

const outgoing = edge => ({ other: edge.to, type: edge.type, reason: edge.reason, isOutgoing: true });
const incoming = edge => ({ other: edge.from, type: edge.type, reason: edge.reason, isOutgoing: false });
const linksOf = detail => [...detail.outgoing.map(outgoing), ...detail.incoming.map(incoming)];

const goesWell = link => RELATED.has(link.type) || (link.type === NEEDS && !link.isOutgoing);
const isNeeded = link => link.type === NEEDS && link.isOutgoing;
const isInstead = link => link.type === INSTEAD;

const distinct = links => [...new Map(links.toReversed().map(link => [link.other, link])).values()].toReversed();
const rowFor = place => link => ({ kind: 'skill', id: link.other, text: link.reason, place });
const group = (name, links, place) => ({ title: name, rows: distinct(links).map(rowFor(place)) });

export function suggestionGroups(detail, side) {
  if (!detail) return [];
  const links = linksOf(detail);
  return [
    group('Goes well with', links.filter(goesWell), side),
    group('Needs first', links.filter(isNeeded), 'in'),
    group('Instead of', links.filter(isInstead), 'replace')
  ].filter(({ rows }) => rows.length);
}

const linkTo = (detail, skill) => detail && linksOf(detail).find(link => link.other === skill);
export function knownLink(known, from, to) {
  const link = linkTo(known.get(from), to) ?? linkTo(known.get(to), from);
  return link ? `${title(link.type)}. ${link.reason}` : '';
}
