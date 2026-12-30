import { esc } from '../../format.js';
import { plural } from './cards.js';
import { suggestionGroups } from './links.js';
import { skillColor, skillsOfTeammate } from './parts.js';

const EDGE = 8;
const SEARCH_WAIT_MS = 120;
const START_LIMIT = 10;

const SIDE_WORDS = { in: 'before', out: 'after' };
export const pickerLabel = near => near ? `Add ${SIDE_WORDS[near.side]} ${near.name}` : 'Add to the workflow';
const KINDS = [
  { kind: 'orchestrator', id: 'Orchestrator', text: 'Reads the reports and decides, with your prompt.', words: 'orchestrator decide decision hub prompt', place: null },
  { kind: 'team', id: 'Team', text: 'Several teammates work on 1 goal at the same time.', words: 'team swarm fan out fan-out parallel group crew', place: null }
];
const hasWord = ({ words }) => word => words.includes(word);
export const fixedRows = text => KINDS.filter(row => text.toLowerCase().split(/\s+/).every(hasWord(row)));
const WANTED = { true: 'Skill, orchestrator or team', false: 'What should be done?' };
const shellMarkup = (label, hasKinds) => `<label for="wf-search">${esc(label)}<input id="wf-search" type="search" role="combobox" aria-expanded="true" aria-controls="wf-options" aria-autocomplete="list" autocomplete="off" spellcheck="false" placeholder="${WANTED[hasKinds]}"></label><div id="wf-options" role="listbox" aria-label="Results"></div><p class="note" id="wf-count" role="status"></p>`;

const describedRow = skill => ({ kind: 'skill', id: skill.id, text: skill.description, place: null });
export const hitRow = hit => ({ kind: hit.kind, id: hit.id, text: hit.description, tip: hit.why, place: null });
const startNote = ({ length }) => length > START_LIMIT ? `Type to search all ${length} skills, and the teammates.` : '';
const kindGroup = hasKinds => hasKinds ? [{ title: 'Orchestrator and team', rows: KINDS }] : [];
export function startOf({ parts: { skills }, known }, near, hasKinds = false) {
  const suggested = near ? suggestionGroups(known.get(near.skill), near.side) : [];
  return { groups: [...kindGroup(hasKinds), ...suggested, { title: 'Skills', rows: skills.slice(0, START_LIMIT).map(describedRow) }], note: startNote(skills) };
}
const clampInside = (value, size, limit) => Math.max(EDGE, Math.min(value, limit - size - EDGE));

const failedSearch = error => ({ hits: [], error: error.message });
const countOf = hits => hits.length ? plural(hits.length, 'result') : 'No skill or teammate matches.';
export const noteOf = answer => answer.error ?? countOf(answer.hits);
const rowsOf = group => group.rows;
export const rowId = ({ kind, place, id }) => `wf-option-${place ?? kind}-${id}`;
const isFirstOf = (row, index, all) => all.findIndex(other => rowId(other) === rowId(row)) === index;
const onlyRowsIn = kept => ({ title, rows }) => ({ title, rows: rows.filter(kept.has, kept) });
const hasRows = ({ rows }) => rows.length > 0;
export const withoutRepeats = groups => groups.map(onlyRowsIn(new Set(groups.flatMap(rowsOf).filter(isFirstOf)))).filter(hasRows);

const ROW_COLORS = { skill: skillColor, orchestrator: () => 'cv-color-orchestrator', team: () => 'cv-color-team', teammate: () => 'cv-plain' };
const colorOf = (parts, row) => ROW_COLORS[row.kind](parts, row.id);
const kindBadge = row => row.kind === 'teammate' ? '<span class="badge">teammate</span>' : '';
const tipOf = row => row.tip ? ` data-tip="${esc(row.tip)}"` : '';
export const optionMarkup = (picker, row, number) =>
  `<div role="option" class="wf-option ${colorOf(picker.store.parts, row)}" id="${esc(rowId(row))}" aria-selected="${number === picker.index}" data-pick="${number}"${tipOf(row)}><strong>${esc(row.id)}</strong>${kindBadge(row)}<span class="wf-option-text">${esc(row.text)}</span></div>`;
const optionsOf = (picker, rows) => rows.map(row => optionMarkup(picker, row, picker.rows.indexOf(row))).join('');
const groupMarkup = picker => ({ title, rows }, number) =>
  `<div role="group" aria-labelledby="wf-group-${number}"><h3 id="wf-group-${number}">${esc(title)}</h3>${optionsOf(picker, rows)}</div>`;

export class SkillPicker {
  constructor(canvas, { store, point, spot, near, label, onPick, hasKinds = false }) {
    Object.assign(this, { store, spot, near, onPick, hasKinds, stage: canvas.stage, teammate: '', index: 0, turn: 0, groups: [], isFinding: false, isPickWanted: false });
    this.box = this.stage.ownerDocument.createElement('div');
    this.box.className = 'wf-picker';
    this.box.innerHTML = shellMarkup(label, hasKinds);
    this.stage.append(this.box);
    this.input = this.box.querySelector('input');
    this.showStart();
    this.box.style.left = `${clampInside(point.x, this.box.offsetWidth, this.stage.clientWidth)}px`;
    this.box.style.top = `${clampInside(point.y, this.box.offsetHeight, this.stage.clientHeight)}px`;
    this.input.focus({ preventScroll: true });
  }

  showStart() {
    const { groups, note } = startOf(this.store, this.near, this.hasKinds);
    this.show(groups, note);
  }

  isUntouched() {
    return !this.input.value.trim() && !this.teammate && this.index === 0;
  }

  refresh() {
    return this.isUntouched() && this.showStart();
  }

  show(all, note) {
    const groups = withoutRepeats(all);
    Object.assign(this, { groups, index: 0, rows: groups.flatMap(rowsOf) });
    this.box.querySelector('#wf-count').textContent = note;
    this.box.querySelector('#wf-options').innerHTML = groups.map(groupMarkup(this)).join('');
    this.input.setAttribute('aria-activedescendant', this.rows.length ? rowId(this.rows[0]) : '');
  }

  step(by) {
    if (!this.rows.length) return;
    this.index = (this.index + by + this.rows.length) % this.rows.length;
    this.box.querySelector('[aria-selected="true"]').setAttribute('aria-selected', 'false');
    const chosen = this.box.querySelector(`[data-pick="${this.index}"]`);
    chosen.setAttribute('aria-selected', 'true');
    chosen.scrollIntoView({ block: 'nearest' });
    this.input.setAttribute('aria-activedescendant', chosen.id);
  }

  search() {
    const text = this.input.value.trim();
    this.turn += 1;
    clearTimeout(this.timer);
    Object.assign(this, { isFinding: text !== '', isPickWanted: false });
    return text ? this.findLater(text, this.turn) : this.showEmpty();
  }

  showEmpty() {
    return this.teammate ? this.showTeammate(this.teammate) : this.showStart();
  }

  findLater(text, turn) {
    this.box.querySelector('#wf-count').textContent = 'Searching…';
    this.timer = setTimeout(this.find.bind(this), SEARCH_WAIT_MS, text, turn);
  }

  async find(text, turn) {
    const answer = await this.store.ctx.api.searchParts({ q: text }).catch(failedSearch);
    return turn === this.turn && this.showAnswer(answer, this.hasKinds ? fixedRows(text) : []);
  }

  showAnswer(answer, kinds) {
    this.isFinding = false;
    const hits = [...kinds, ...answer.hits.map(hitRow)];
    this.show([{ title: 'Results', rows: hits }], noteOf({ ...answer, hits }));
    return this.isPickWanted && this.pick();
  }

  showTeammate(name) {
    this.teammate = name;
    this.input.value = '';
    this.show([{ title: `Skills of ${name}`, rows: skillsOfTeammate(this.store.parts, name).map(describedRow) }], '');
    this.input.focus({ preventScroll: true });
  }

  pick(index = this.index) {
    const row = this.rows[index];
    return row && this.take(row);
  }

  pickFound() {
    this.isPickWanted = this.isFinding;
    return !this.isFinding && this.pick();
  }

  take(row) {
    return row.kind === 'teammate' ? this.showTeammate(row.id) : this.onPick(row, this);
  }

  close() {
    this.turn += 1;
    clearTimeout(this.timer);
    this.box.remove();
  }
}
