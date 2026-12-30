import { esc } from '../../format.js';
import { plural } from './cards.js';
import { suggestionGroups } from './links.js';
import { skillColor, skillsOfTeammate } from './parts.js';

const EDGE = 8;
const SEARCH_WAIT_MS = 120;
const ALL_LIMIT = 40;

const SIDE_WORDS = { in: 'before', out: 'after' };
export const pickerLabel = near => near ? `Add a skill ${SIDE_WORDS[near.side]} ${near.name}` : 'Add a skill';
const shellMarkup = label => `<label for="wf-search">${esc(label)}<input id="wf-search" type="search" role="combobox" aria-expanded="true" aria-controls="wf-options" aria-autocomplete="list" autocomplete="off" spellcheck="false" placeholder="What should be done?"></label><div id="wf-options" role="listbox" aria-label="Skills"></div><p class="note" id="wf-count" role="status"></p>`;

const describedRow = skill => ({ kind: 'skill', id: skill.id, text: skill.description, place: null });
export const hitRow = hit => ({ kind: hit.kind, id: hit.id, text: hit.description, tip: hit.why, place: null });
const clampInside = (value, size, limit) => Math.max(EDGE, Math.min(value, limit - size - EDGE));

const failedSearch = error => ({ hits: [], error: error.message });
const countOf = hits => hits.length ? plural(hits.length, 'result') : 'No skill or teammate matches.';
export const noteOf = answer => answer.error ?? countOf(answer.hits);
const rowsOf = group => group.rows;

const colorOf = (parts, row) => row.kind === 'skill' ? skillColor(parts, row.id) : 'cv-plain';
const kindBadge = row => row.kind === 'teammate' ? '<span class="badge">teammate</span>' : '';
const tipOf = row => row.tip ? ` data-tip="${esc(row.tip)}"` : '';
export const optionMarkup = (picker, row, number) =>
  `<div role="option" class="wf-option ${colorOf(picker.store.parts, row)}" id="wf-option-${number}" aria-selected="${number === picker.index}" data-pick="${number}"${tipOf(row)}><strong>${esc(row.id)}</strong>${kindBadge(row)}<span class="wf-option-text">${esc(row.text)}</span></div>`;
const optionsOf = (picker, rows) => rows.map(row => optionMarkup(picker, row, picker.rows.indexOf(row))).join('');
const groupMarkup = picker => ({ title, rows }, number) =>
  `<div role="group" aria-labelledby="wf-group-${number}"><h3 id="wf-group-${number}">${esc(title)}</h3>${optionsOf(picker, rows)}</div>`;

export class SkillPicker {
  constructor(canvas, { store, point, spot, near, label, onPick }) {
    Object.assign(this, { store, spot, near, onPick, stage: canvas.stage, teammate: '', index: 0, turn: 0, groups: [], isFinding: false, isPickWanted: false });
    this.box = this.stage.ownerDocument.createElement('div');
    this.box.className = 'wf-picker';
    this.box.innerHTML = shellMarkup(label);
    this.stage.append(this.box);
    this.input = this.box.querySelector('input');
    this.showStart();
    this.box.style.left = `${clampInside(point.x, this.box.offsetWidth, this.stage.clientWidth)}px`;
    this.box.style.top = `${clampInside(point.y, this.box.offsetHeight, this.stage.clientHeight)}px`;
    this.input.focus({ preventScroll: true });
  }

  showStart() {
    const { skills } = this.store.parts;
    const suggested = this.near ? suggestionGroups(this.store.known.get(this.near.skill), this.near.side) : [];
    const rest = { title: 'All skills', rows: skills.slice(0, ALL_LIMIT).map(describedRow) };
    this.show([...suggested, rest], skills.length > ALL_LIMIT ? 'Type to search all skills and teammates.' : '');
  }

  isUntouched() {
    return !this.input.value.trim() && !this.teammate && this.index === 0;
  }

  refresh() {
    return this.isUntouched() && this.showStart();
  }

  show(groups, note) {
    Object.assign(this, { groups, index: 0, rows: groups.flatMap(rowsOf) });
    this.box.querySelector('#wf-count').textContent = note;
    this.box.querySelector('#wf-options').innerHTML = groups.map(groupMarkup(this)).join('');
    this.input.setAttribute('aria-activedescendant', this.rows.length ? `wf-option-${this.index}` : '');
  }

  step(by) {
    if (!this.rows.length) return;
    this.index = (this.index + by + this.rows.length) % this.rows.length;
    this.box.querySelector('[aria-selected="true"]').setAttribute('aria-selected', 'false');
    const chosen = this.box.querySelector(`#wf-option-${this.index}`);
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
    this.timer = setTimeout(this.find.bind(this), SEARCH_WAIT_MS, text, turn);
  }

  async find(text, turn) {
    const answer = await this.store.ctx.api.searchParts({ q: text }).catch(failedSearch);
    return turn === this.turn && this.showAnswer(answer);
  }

  showAnswer(answer) {
    this.isFinding = false;
    this.show([{ title: 'Results', rows: answer.hits.map(hitRow) }], noteOf(answer));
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
