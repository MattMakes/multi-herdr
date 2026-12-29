import { esc } from '../../format.js';
import { suggestionGroups } from './links.js';
import { skillColor, skillsOfTeammate } from './parts.js';

const EDGE = 8;
const SEARCH_WAIT_MS = 120;
const ALL_LIMIT = 40;

const SHELL = `<label for="wf-search">Add a skill<input id="wf-search" type="search" role="combobox" aria-expanded="true" aria-controls="wf-options" aria-autocomplete="list" autocomplete="off" spellcheck="false" placeholder="What should be done?"></label><div id="wf-options" role="listbox" aria-label="Skills"></div><p class="note" id="wf-count" role="status"></p>`;

const describedRow = skill => ({ kind: 'skill', id: skill.id, text: skill.description, place: null });
const hitRow = hit => ({ kind: hit.kind, id: hit.id, text: hit.why || hit.description, place: null });
const clampInside = (value, size, limit) => Math.max(EDGE, Math.min(value, limit - size - EDGE));

export class SkillPicker {
  constructor(canvas, { store, point, spot, near, onPick }) {
    Object.assign(this, { store, spot, near, onPick, stage: canvas.stage, teammate: '', index: 0, turn: 0, groups: [] });
    this.box = this.stage.ownerDocument.createElement('div');
    this.box.className = 'wf-picker';
    this.box.innerHTML = SHELL;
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
    const rest = { title: suggested.length ? `Next to ${this.near.skill}: all skills` : 'All skills', rows: skills.slice(0, ALL_LIMIT).map(describedRow) };
    this.show([...suggested, rest], skills.length > ALL_LIMIT ? 'Type to search all skills and teammates.' : '');
  }

  refresh() {
    if (!this.input.value.trim() && !this.teammate && this.index === 0) this.showStart();
  }

  show(groups, note) {
    Object.assign(this, { groups, index: 0, rows: groups.flatMap(({ rows }) => rows) });
    this.box.querySelector('#wf-count').textContent = note;
    this.draw();
  }

  draw() {
    let index = 0;
    const row = item => {
      const id = index;
      index += 1;
      const color = item.kind === 'skill' ? skillColor(this.store.parts, item.id) : 'cv-plain';
      const kind = item.kind === 'teammate' ? '<span class="badge">teammate</span>' : '';
      return `<div role="option" class="wf-option ${color}" id="wf-option-${id}" aria-selected="${id === this.index}" data-pick="${id}"><strong>${esc(item.id)}</strong>${kind}<span class="wf-option-text">${esc(item.text)}</span></div>`;
    };
    const group = ({ title, rows }, number) => `<div role="group" aria-labelledby="wf-group-${number}"><h3 id="wf-group-${number}">${esc(title)}</h3>${rows.map(row).join('')}</div>`;
    this.box.querySelector('#wf-options').innerHTML = this.groups.map(group).join('');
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
    const turn = this.turn += 1;
    clearTimeout(this.timer);
    if (!text) return this.teammate ? this.showTeammate(this.teammate) : this.showStart();
    this.timer = setTimeout(() => this.find(text, turn), SEARCH_WAIT_MS);
  }

  async find(text, turn) {
    const answer = await this.store.ctx.api.searchParts({ q: text }).catch(error => ({ hits: [], error: error.message }));
    if (turn !== this.turn) return;
    const note = answer.error ?? (answer.hits.length ? '' : 'No skill or teammate matches.');
    this.show([{ title: 'Results', rows: answer.hits.map(hitRow) }], note);
  }

  showTeammate(name) {
    this.teammate = name;
    this.input.value = '';
    this.show([{ title: `Skills of ${name}`, rows: skillsOfTeammate(this.store.parts, name).map(describedRow) }], '');
    this.input.focus({ preventScroll: true });
  }

  pick(index = this.index) {
    const row = this.rows[index];
    if (!row) return;
    if (row.kind === 'teammate') return this.showTeammate(row.id);
    this.onPick(row, this);
  }

  close() {
    this.turn += 1;
    clearTimeout(this.timer);
    this.box.remove();
  }
}
