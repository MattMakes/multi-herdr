import { GraphCanvas } from '../../canvas/canvas.js';
import { NODE_W, PORT_Y } from '../../canvas/layout.js';
import { rewrite } from '../../canvas/markup.js';
import { revealing, toGraph } from '../../canvas/viewport.js';
import { homeOf } from '../../canvas/spread.js';
import { canvasModel, cardsOf, numbered, offersAll, teammateChoices, teammateNow } from './cards.js';
import { LIMITS, addPicked, addWork, connect, disconnect, link, linkRefusal, nodeOf, removeNode, resized, setSkills, updateNode } from './graph.js';
import { canRedo, canUndo, redo, undo } from './history.js';
import { skillsOf, withSkills } from './kinds.js';
import { makeTeam, teamRefusal, toggled } from './make-team.js';
import {
  KEYS_MARKUP, LEAVE_MARKUP, bannerMarkup, chooserMarkup, deleteMarkup, hasMarks, inspectorMarkup, listMarkup, marksMarkup, outlineMarkup, startMarkup, stateMarkup, titleMarkup, toolbarMarkup
} from './panels.js';
import { linkedTeammates, otherTeammates } from './parts.js';
import { SkillPicker, pickerLabel } from './picker.js';
import { approve, chooseEffort, chooseModel, chooseTeammate, goToDefault, secondOf } from './runs-on.js';
import { copyJson, exportJson, openCopy, openImport } from './share.js';
import * as model from './store.js';
import { MOST_MEMBERS, addMember, changeCount, combinerFor, countText, dropMember, high, newTeam, setAtLeast, setCombine, setPlanner, setRange, setWay, sizeText } from './team.js';
import { withWorker, workerOf } from './workers.js';

const NOTICE_MS = 6000;
const RANK_WAIT_MS = 150;
const PHONE = '(max-width: 540px)';
const SHELL = `<aside class="rb-picker" aria-label="Workflows"><div data-region="chooser"></div><div class="stack wf-list-body" id="wf-list-body"><div class="stack" data-region="start"></div><label for="wf-filter">Search workflows<input id="wf-filter" type="search" data-field="search" autocomplete="off"></label><div class="stack" data-region="list" role="group" aria-label="Workflows. The arrow keys go from one to the next."></div></div></aside>
<section class="rb-main wf-main" aria-label="Editor"><div class="rb-bar wf-bar"><div class="wf-title" data-region="title"></div><div class="wf-state" role="status" data-region="state"></div><div class="lineup" role="group" aria-label="Actions of the workflow" data-region="toolbar"></div></div><div data-region="banner"></div>
<div class="wf-stage" role="application" aria-label="Workflow canvas. The steps and links are also a text list below."></div><div class="wf-marks-place" role="group" aria-label="Selected steps" data-region="marks"></div></section>
<aside class="card wf-inspector" aria-label="Details" data-region="inspector"></aside>
<div class="wf-texts"><details class="rb-ideas" id="wf-outline"><summary id="wf-outline-toggle">Steps and links as text</summary><div data-region="outline"></div></details><details class="rb-ideas"><summary id="wf-keys-toggle">Keys of the canvas</summary>${KEYS_MARKUP}</details></div>`;

const REGIONS = { chooser: chooserMarkup, start: startMarkup, list: listMarkup, title: titleMarkup, state: stateMarkup, toolbar: toolbarMarkup, banner: bannerMarkup, marks: view => marksMarkup(view), outline: outlineMarkup, inspector: inspectorMarkup };

const isLost = (graph, selection) => selection?.edge
  ? !graph.edges.some(edge => edge.from === selection.edge.from && edge.to === selection.edge.to)
  : Boolean(selection) && !nodeOf(graph, selection.node);
const hasRole = (graph, { node, role }) => Boolean(role && workerOf(nodeOf(graph, node), role)?.teammate !== undefined);
const kept = (graph, selection) => selection?.role && !hasRole(graph, selection) ? { node: selection.node } : selection;
const isIn = graph => id => Boolean(nodeOf(graph, id));
const withKnownMarks = (graph, { many, ...selection }) => {
  const known = many.filter(isIn(graph));
  return known.length ? { ...selection, many: known } : selection;
};
const keptMarks = (graph, selection) => selection?.many ? withKnownMarks(graph, selection) : selection;
const stillThere = (graph, selection) => isLost(graph, selection) ? null : keptMarks(graph, kept(graph, selection));
const isTyping = target => Boolean(target.closest('input, textarea, select, button, summary'));

const HOOKS = {
  onSelect: (editor, selection) => editor.keepSelection(selection),
  onMove: (editor, id, place, group) => editor.change(updateNode(editor.graph(), id, editor.homeOf({ id }, place)), group),
  onTap: (editor, id, event) => event.shiftKey ? editor.markWithPointer(id) : editor.store.selection?.role && editor.select({ node: id }),
  onConnect: (editor, pair, old) => editor.apply(link(editor.graph(), old, pair), old ? { edge: pair } : editor.store.selection, linked(editor, pair)),
  onDropOutside: (editor, point, fixed) => editor.openPicker(point, { ...fixed, isWire: true }),
  onBlank: (editor, point) => editor.openPicker(point, null),
  onView: (editor, viewport) => editor.keepViewport(viewport),
  refusal: (editor, pair, old) => linkRefusal(editor.graph(), old, pair)
};
const nameIn = (editor, id) => numbered(nodeOf(editor.graph(), id));
const pairIn = (editor, { from, to }) => `${nameIn(editor, from)} to ${nameIn(editor, to)}`;
const linked = (editor, pair) => `Linked ${pairIn(editor, pair)}.`;
const unlinked = (editor, pair) => `Removed the link from ${pairIn(editor, pair)}.`;

const boundTo = editor => ([name, run]) => [name, run.bind(null, editor)];
const hooksOf = editor => ({ noun: 'step', ...Object.fromEntries(Object.entries(HOOKS).map(boundTo(editor))) });

const FULL = `A workflow has at most ${LIMITS.nodes} steps.`;
const hasCommandKey = event => event.metaKey || event.ctrlKey;
const commandFor = event => hasCommandKey(event) ? COMMAND_KEYS[event.key.toLowerCase()] : null;
const leavesButton = ({ key, target }) => key === 'Escape' && Boolean(target.closest('.cv-node button'));
const isPlainKey = event => !hasCommandKey(event) && !event.altKey && (!isTyping(event.target) || leavesButton(event));
const runFor = event => commandFor(event) ?? (isPlainKey(event) ? STAGE_KEYS[event.key] : null);

const openNow = (editor, { id, skill }) => id ? editor.openFromList(id) : editor.startWith(skill);
const reading = id => store => model.openWorkflow(store, id);
const closeList = async store => {
  store.isListOpen = false;
};
const openRequest = (store, request) => openNow(store.editor, request);

const twinOf = (fresh, live) => fresh.querySelector(`#${CSS.escape(live.id)}`);
const holds = element => child => child.contains(element);
function rewriteAround(region, live, fresh, twin) {
  if (region === live) return;
  const [kept, copy] = [[...region.children].find(holds(live)), [...fresh.children].find(holds(twin))];
  rewriteAround(kept, live, copy, twin);
  const nodes = [...fresh.childNodes];
  [...region.childNodes].filter(node => node !== kept).forEach(node => node.remove());
  kept.before(...nodes.slice(0, nodes.indexOf(copy)));
  kept.after(...nodes.slice(nodes.indexOf(copy) + 1));
}

const keepOpen = region => ({ id, open }) => Object.assign(region.querySelector(`#${CSS.escape(id)}`) ?? {}, { open });
const openState = ({ id, open }) => ({ id, open });
function rewriteKeepingOpen(region, markup) {
  const details = [...region.querySelectorAll('details[id]')].map(openState);
  rewriteBesideChoice(region, markup);
  details.forEach(keepOpen(region));
}

const nameOfOption = ({ value, textContent }) => [value, textContent];
const nameFrom = names => option => {
  option.textContent = names.get(option.value) ?? option.textContent;
};
function keepChoice(region, live, fresh, twin) {
  [...live.options].forEach(nameFrom(new Map([...twin.options].map(nameOfOption))));
  rewriteAround(region, live, fresh, twin);
}
function rewriteBesideChoice(region, markup) {
  const live = region.querySelector('select[id]:focus');
  const fresh = region.cloneNode(false);
  fresh.innerHTML = markup;
  const twin = live && twinOf(fresh, live);
  return twin && twin.value === live.value ? keepChoice(region, live, fresh, twin) : rewrite(region, markup);
}

const PROBLEM_TEXTS = '#wf-problem-texts';
function refreshProblems(region, markup) {
  const live = region.querySelector(PROBLEM_TEXTS);
  if (!live) return;
  const fresh = region.cloneNode(false);
  fresh.innerHTML = markup;
  live.innerHTML = fresh.querySelector(PROBLEM_TEXTS).innerHTML;
}
const refreshRegion = (region, markup, keepsDom) => keepsDom ? refreshProblems(region, markup) : rewriteKeepingOpen(region, markup);

const NEW_WORK = {
  orchestrator: () => ({ work: { orchestrator: { prompt: '' } }, field: 'wf-prompt' }),
  team: ({ store }, { near }) => ({ work: { team: newTeam(nodeOf(model.graphOf(store), near?.id), store.parts) }, field: 'wf-goal' })
};
const isRole = selection => ({ id, role }) => selection?.node === id && selection.role === role;
const markRole = selection => mini => mini.classList.toggle('is-on', isRole(selection)(mini.dataset));

const MATE_SELECT = 'select[data-of]';
const isWanted = (select, wanted) => select.dataset.of === wanted || select === select.ownerDocument.activeElement;
const fillFrom = (view, wanted, filled) => select => {
  const node = nodeOf(view.graph, select.dataset.of);
  const markup = offersAll(view) || isWanted(select, wanted) ? teammateChoices(view, node) : teammateNow(node);
  if ((filled.get(select) ?? teammateNow(node)) !== markup) select.innerHTML = markup;
  filled.set(select, markup);
};

const isOther = skill => other => other !== skill;
const always = value => () => value;
const withoutMember = role => team => dropMember(team, Number(role));
const withSkill = (skill, name) => worker => ({ worker: withSkills(worker, [...skillsOf(worker), skill]), notice: `Added the skill ${skill} to ${name}.` });
const withoutSkill = (skill, name) => worker => ({ worker: withSkills(worker, skillsOf(worker).filter(isOther(skill))), notice: `Removed the skill ${skill} from ${name}.` });
const withMate = (graph, node, teammate) => teammate === node.teammate ? graph : updateNode(graph, node.id, chooseTeammate(node, 'run', teammate));
const toastIn = ({ ctx }) => error => ctx.toast(error.message);

export class Editor {
  constructor(host, store) {
    Object.assign(this, { host, store, written: {}, picker: null, filled: new WeakMap() });
    host.innerHTML = SHELL;
    host.querySelector('#wf-filter').value = store.search;
    this.canvas = new GraphCanvas(host.querySelector('.wf-stage'), hooksOf(this));
    host.addEventListener('click', this.onClick.bind(this));
    host.addEventListener('input', this.onInput.bind(this));
    host.addEventListener('keydown', this.onKey.bind(this));
    this.canvas.stage.addEventListener('pointerdown', this.onStageDown.bind(this));
    this.canvas.stage.addEventListener('pointerup', this.revealNode.bind(this));
    this.canvas.stage.addEventListener('focusin', this.onStageFocus.bind(this));
    host.querySelector('#wf-outline').open = matchMedia(PHONE).matches;
    this.paint();
    this.learn();
  }

  graph() {
    return model.graphOf(this.store);
  }

  keepSelection(selection) {
    const wasOpen = this.isPanelOpen;
    this.store.selection = selection;
    this.showSelection(model.viewOf(this.store));
    this.isRevealWanted = this.isPanelOpen && !wasOpen;
    this.learn();
    return this.canvas.gesture || this.revealNode();
  }

  showSelection(view) {
    this.frame(view);
    this.write('toolbar', toolbarMarkup(view));
    this.write('state', stateMarkup(view));
    this.write('inspector', inspectorMarkup(view));
    this.offerTeammates(view, view.selection?.node);
    this.paintRole(view.selection);
  }

  paintRole(selection) {
    this.canvas.world.querySelectorAll('.wf-mini').forEach(markRole(selection));
  }

  homeOf(card, place) {
    return homeOf(cardsOf(model.viewOf(this.store)), card, place);
  }

  mark(id, marks) {
    const many = toggled(marks, id);
    this.store.selection = { node: id, ...many.length ? { many } : {} };
    this.paint();
    this.canvas.say(many.length === 1 ? 'Selected 1 step for a team. Select 1 more: go to it and press m, or Shift and click it.' : '');
  }

  markWithPointer(id) {
    const { node, many = node && node !== id ? [node] : [] } = this.store.selection ?? {};
    this.mark(id, many);
    this.canvas.nodeElement(id).focus({ preventScroll: true });
  }

  markSelected() {
    const node = this.selectedNode();
    return node && model.canEdit(this.store) && this.mark(node.id, this.store.selection.many);
  }

  clearMarks() {
    const { node } = this.store.selection;
    this.store.selection = { node };
    this.paint();
    this.canvas.nodeElement(node).focus({ preventScroll: true });
  }

  makeTeam() {
    const { selection } = this.store;
    return selection?.node && model.canEdit(this.store) && this.makeTeamOf(hasMarks(this.store) ? selection.many : [selection.node]);
  }

  makeTeamOf(ids) {
    const refusal = teamRefusal(this.graph(), ids);
    return refusal ? this.canvas.say(refusal) : this.showTeam(makeTeam(this.graph(), ids));
  }

  showTeam({ graph, id, notice }) {
    this.store.selection = { node: id };
    this.changeAndSay(graph, notice);
    this.canvas.goTo(id);
    this.focusField('wf-goal');
  }

  toggleTeam(id) {
    const { openTeams } = this.store;
    const isOpen = !openTeams.has(id);
    this.store.openTeams = new Set(isOpen ? [...openTeams, id] : [...openTeams].filter(isOther(id)));
    this.canvas.say(isOpen ? 'The team is open.' : 'The team is closed.');
    this.store.selection = { node: id };
    this.paint();
    this.canvas.setViewport(revealing(this.canvas.viewport, this.canvas.nodeOf(id), this.canvas.size()));
  }

  toggleSelectedTeam() {
    const node = this.selectedNode();
    return node?.team && this.toggleTeam(node.id);
  }

  showRole(node, role) {
    this.select({ node, role: String(role) });
  }

  editRole(node, role) {
    this.showRole(node, role);
    this.focusField('wf-panel-title');
  }

  backToTeam(id) {
    this.select({ node: id });
    this.focusField('wf-panel-title');
  }

  editTeam(id, edit, notice) {
    this.changeAndSay(resized(this.graph(), id, { team: edit(nodeOf(this.graph(), id).team) }), notice);
  }

  editTeamAndSay(id, edit) {
    const { team, notice } = edit(nodeOf(this.graph(), id).team);
    this.editTeam(id, always(team), notice);
  }

  count({ of, role, by }) {
    const { team } = nodeOf(this.graph(), of);
    const isOver = Number(by) > 0 && high(team) >= MOST_MEMBERS;
    return isOver ? this.canvas.say(`${MOST_MEMBERS} members is the most.`) : this.showCount(of, role, changeCount(team, Number(role), Number(by)));
  }

  showCount(of, role, team) {
    const member = team.members[role];
    this.editTeam(of, always(team), `${member.teammate}: ${countText(member)}. The team has ${sizeText(team)}.`);
  }

  addMember(id) {
    const { team } = nodeOf(this.graph(), id);
    const { parts, known } = this.store;
    const linked = linkedTeammates(parts, known, skillsOf(team.members[0] ?? {})[0]);
    this.editTeam(id, () => addMember(team, [...linked, ...otherTeammates(parts, linked)]), 'Added a kind of member. Choose its teammate and number.');
    this.editRole(id, team.members.length);
  }

  dropMember({ of, role }) {
    this.store.selection = { node: of };
    this.editTeam(of, withoutMember(role), 'Removed the member. Undo brings it back.');
    this.focusField('wf-panel-title');
  }

  frame(view) {
    this.isPanelOpen = !hasMarks(view) && (view.isAboutOpen || Boolean(view.selection));
    this.host.classList.toggle('is-panel-open', this.isPanelOpen);
    this.host.classList.toggle('is-list-open', view.isListOpen);
  }

  revealNode() {
    const node = this.isRevealWanted && this.canvas.nodeOf(this.store.selection?.node);
    this.isRevealWanted = false;
    return node && this.canvas.setViewport(revealing(this.canvas.viewport, node, this.canvas.size()));
  }

  keepViewport(viewport) {
    this.store.viewport = viewport;
  }

  paint(typedIn) {
    const view = model.viewOf(this.store);
    this.frame(view);
    Object.keys(REGIONS).forEach(name => this.write(name, REGIONS[name](view), name === typedIn));
    Object.assign(this.canvas, { selection: view.selection, viewport: view.viewport });
    this.canvas.show(canvasModel(view));
    this.offerTeammates(view, view.selection?.node);
    this.paintRole(view.selection);
  }

  offerTeammates(view, wanted) {
    this.canvas.world.querySelectorAll(MATE_SELECT).forEach(fillFrom(view, wanted, this.filled));
  }

  offerIn(select) {
    return select && this.offerTeammates(model.viewOf(this.store), select.dataset.of);
  }

  onStageFocus(event) {
    return this.offerIn(event.target.closest(MATE_SELECT));
  }

  write(name, markup, keepsDom) {
    const isNew = this.written[name] !== markup;
    this.written[name] = markup;
    return isNew && refreshRegion(this.host.querySelector(`[data-region="${name}"]`), markup, keepsDom);
  }

  tell(text) {
    this.showNotice('');
    this.showNotice(text);
    clearTimeout(this.noticeTimer);
    this.noticeTimer = setTimeout(this.showNotice.bind(this), NOTICE_MS, '');
  }

  showNotice(text) {
    this.store.notice = text;
    this.write('state', stateMarkup(model.viewOf(this.store)));
  }

  change(graph, group, typedIn, notice = '') {
    model.change(this.store, graph, group);
    this.canvas.say(notice);
    this.settle(typedIn);
  }

  changeAndSay(graph, notice) {
    this.change(graph, undefined, undefined, notice);
  }

  settle(typedIn) {
    this.store.selection = stillThere(this.graph(), this.store.selection);
    this.paint(typedIn);
    this.learn();
  }

  async learn() {
    const [hasLinks, hasChoices] = await Promise.all([model.learnLinks(this.store), model.learnChoices(this.store)]);
    return (hasLinks || hasChoices) && this.store.editor.showLinks();
  }

  askAgain() {
    model.forgetFailedChoices(this.store);
    this.settle();
  }

  editWorker({ of, role }, edit) {
    const node = nodeOf(this.graph(), of);
    const { worker, notice } = edit(workerOf(node, role));
    this.changeAndSay(updateNode(this.graph(), of, withWorker(node, role, worker)), notice);
  }

  showLinks() {
    this.paint();
    this.picker?.refresh();
  }

  apply({ graph, refused }, selection, notice) {
    return refused ? this.refuse(refused) : this.accept(graph, selection, notice);
  }

  refuse(reason) {
    this.canvas.say(reason);
    this.written.inspector = null;
    this.paint();
  }

  accept(graph, selection, notice) {
    this.store.selection = selection;
    this.changeAndSay(graph, notice);
  }

  travel({ canMove, move, notice }) {
    return model.canEdit(this.store) && canMove(this.store.history) && this.goBackTo(move(this.store.history), notice);
  }

  goBackTo(history, notice) {
    model.setHistory(this.store, history);
    this.canvas.say(notice);
    this.settle();
  }

  select(selection) {
    this.canvas.choose(selection);
  }

  selectedNode() {
    return nodeOf(this.graph(), this.store.selection?.node);
  }

  openPicker(point, near) {
    return model.canEdit(this.store) && this.pickOrRefuse(point, near);
  }

  pickOrRefuse(point, near) {
    return this.graph().nodes.length < LIMITS.nodes ? this.showPicker(point, near) : this.canvas.say(FULL);
  }

  showPicker(point, near) {
    const node = nodeOf(this.graph(), near?.id);
    const place = node && { ...near, skill: node.skill, name: numbered(node) };
    this.startPicker(point, { near: place, label: pickerLabel(place), onPick: this.addRow.bind(this), hasKinds: true });
  }

  startPicker(point, options) {
    this.closePicker();
    this.canvas.stage.scrollIntoView({ block: 'nearest' });
    const spot = this.homeOf({ id: '' }, toGraph(this.canvas.viewport, point));
    this.picker = new SkillPicker(this.canvas, { store: this.store, point, spot, ...options });
  }

  workerName({ of, role }) {
    return role ? `${workerOf(nodeOf(this.graph(), of), role).teammate} in ${nameIn(this, of)}` : nameIn(this, of);
  }

  growNode(at) {
    this.startPicker(middleOf(this.canvas), { near: null, label: `Add a skill to ${this.workerName(at)}`, onPick: this.addToNode.bind(this, at) });
  }

  addToNode(at, row) {
    this.closePicker();
    this.editWorker(at, withSkill(row.id, this.workerName(at)));
    return at.role ? this.editRole(at.of, at.role) : this.canvas.goTo(at.of);
  }

  dropSkill({ id: skill, ...at }) {
    this.editWorker(at, withoutSkill(skill, this.workerName(at)));
    this.focusField('wf-panel-title');
  }

  addAfter(id) {
    this.canvas.goTo(id);
    this.openPickerForSelection(middleOf(this.canvas));
  }

  edit(selection) {
    this.select(selection);
    this.focusField('wf-panel-title');
  }

  remove(selection) {
    this.select(selection);
    this.deleteSelection();
  }

  openPickerForSelection(point) {
    const node = this.selectedNode();
    this.openPicker(point, node ? { id: node.id, side: 'out', isWire: false } : null);
  }

  closePicker() {
    this.picker?.close();
    this.picker = null;
  }

  addRow(row, picker) {
    return row.kind === 'skill' ? this.addSkill(row, picker) : this.addKind(row.kind, picker);
  }

  addKind(kind, picker) {
    const { work, field } = NEW_WORK[kind](this, picker);
    this.closePicker();
    this.showAdded(addWork(this.graph(), work, picker, picker.near?.side), picker);
    this.focusField(field);
  }

  async addSkill(row, picker) {
    this.closePicker();
    await model.learnLinks(this.store, [row.id]);
    const teammate = picker.teammate || (linkedTeammates(this.store.parts, this.store.known, row.id)[0] ?? '');
    return row.place === 'replace' ? this.replaceSkill(picker.near.id, row.id, teammate) : this.addNode(row, picker, teammate);
  }

  replaceSkill(id, skill, teammate) {
    const node = nodeOf(this.graph(), id);
    const [old, ...others] = skillsOf(node);
    this.changeAndSay(setSkills(withMate(this.graph(), node, teammate), id, [skill, ...others]), `Replaced ${old} with ${skill}.`);
    this.canvas.goTo(id);
  }

  addNode(row, picker, teammate) {
    this.showAdded(addPicked(this.graph(), row, picker, teammate), picker);
  }

  showAdded(added, picker) {
    const { id } = added.nodes.at(-1);
    this.changeAndSay(added, `Added ${numbered(nodeOf(added, id))}${picker.near ? ` and linked it to ${nameIn(this, picker.near.id)}` : ''}.`);
    this.canvas.goTo(id);
  }

  deleteSelection() {
    const { selection } = this.store;
    if (!selection || !model.canEdit(this.store)) return;
    if (hasMarks(this.store)) return this.deleteMarked(selection.many);
    const { node, edge } = selection;
    const notice = node ? `Deleted ${nameIn(this, node)}. Undo brings it back.` : unlinked(this, edge);
    this.changeAndSay(node ? removeNode(this.graph(), node) : disconnect(this.graph(), edge.from, edge.to), notice);
    this.canvas.focus();
  }

  deleteMarked(ids) {
    this.changeAndSay(ids.reduce(removeNode, this.graph()), `Deleted ${ids.length} steps. Undo brings them back.`);
    this.canvas.focus();
  }

  unlink({ from, to }) {
    this.changeAndSay(disconnect(this.graph(), from, to), unlinked(this, { from, to }));
  }

  onStageDown(event) {
    this.offerIn(event.target.closest(MATE_SELECT));
    return !event.target.closest('.wf-picker') && this.closePicker();
  }

  onClick(event) {
    const option = event.target.closest('[data-pick]');
    return option ? this.picker.pick(Number(option.dataset.pick)) : this.press(event.target.closest('[data-wf]'));
  }

  press(button) {
    return button && CLICKS[button.dataset.wf](this, button.dataset);
  }

  onInput({ target }) {
    return target.id === 'wf-search' ? this.picker.search() : FIELDS[target.dataset.field]?.(this, target.value, target.dataset);
  }

  onKey(event) {
    const step = event.target.closest('[data-region="list"]') && LIST_STEPS[event.key];
    return step ? this.runKey(event, step) : this.onEditorKey(event);
  }

  onEditorKey(event) {
    return this.picker?.box.contains(event.target) ? this.onPickerKey(event) : this.onStageKey(event);
  }

  onStageKey(event) {
    const run = runFor(event);
    return run && this.runKey(event, run);
  }

  onPickerKey(event) {
    const run = PICKER_KEYS[event.key];
    return run ? this.runKey(event, run) : event.stopPropagation();
  }

  runKey(event, run) {
    event.preventDefault();
    event.stopPropagation();
    run(this, event);
  }

  escape() {
    return this.canvas.gesture ? this.canvas.cancelGesture() : this.deselect();
  }

  deselect() {
    return this.store.selection?.many ? this.clearMarks() : this.leaveSelection(this.store.selection ?? {});
  }

  leaveSelection({ role, node }) {
    return role ? this.leaveRole(node) : this.selectNothing();
  }

  leaveRole(id) {
    this.select({ node: id });
    this.canvas.nodeElement(id).focus({ preventScroll: true });
  }

  selectNothing() {
    this.select(null);
    this.canvas.focus();
  }

  stepInList(by) {
    const rows = [...this.host.querySelectorAll('[data-region="list"] .rb-run')];
    const index = rows.findIndex(row => row.tabIndex === 0);
    const next = rows[Math.max(0, Math.min(rows.length - 1, index + by))];
    rows[index].tabIndex = -1;
    next.tabIndex = 0;
    next.focus();
  }

  rankLater() {
    clearTimeout(this.rankTimer);
    this.rankTimer = this.store.search.trim() ? setTimeout(this.rank.bind(this), RANK_WAIT_MS) : null;
  }

  async rank() {
    await model.rankList(this.store);
    this.store.editor.paint();
  }

  share(work) {
    return work(this.store).catch(toastIn(this.store));
  }

  toggleList() {
    this.store.isListOpen = !this.store.isListOpen;
    this.paint();
  }

  showAbout() {
    this.store.isAboutOpen = true;
    this.select(null);
    this.focusField('wf-panel-title');
  }

  hidePanel() {
    this.store.isAboutOpen = false;
    this.selectNothing();
  }

  toggleAbout() {
    return this.store.isAboutOpen && !this.store.selection ? this.hidePanel() : this.showAbout();
  }

  focusPanel() {
    return this.store.selection ? this.focusField('wf-panel-title') : this.showAbout();
  }

  async openFromList(id) {
    const { isListOpen } = this.store;
    await this.run(id === this.store.id ? closeList : reading(id));
    return isListOpen && !this.store.isListOpen && this.store.editor.showCanvas();
  }

  showCanvas() {
    this.host.querySelector('.wf-main').scrollIntoView();
    this.canvas.focus();
  }

  focusField(id) {
    this.host.querySelector(`#${id}`)?.focus();
  }

  async run(work) {
    const pending = work(this.store);
    this.canvas.say('');
    this.store.editor.paint();
    await pending.catch(toastIn(this.store));
    this.store.editor.written.inspector = null;
    this.store.editor.settle();
  }

  async save() {
    return model.canEdit(this.store) && model.isDirty(this.store) && this.saveNow();
  }

  async saveNow() {
    await this.run(model.save);
    return this.store.field === 'name' && this.store.editor.askForName();
  }

  askForName() {
    this.showAbout();
    this.focusField('wf-name');
  }

  leaveFor(go) {
    return model.isDirty(this.store) ? askToLeave(this.store, go) : go();
  }

  fulfil(request) {
    return this.leaveFor(openRequest.bind(null, this.store, request));
  }

  startWith(skill) {
    if (!model.canWrite(this.store)) return this.canvas.say('This page only reads now, so it cannot start a workflow.');
    model.startNew(this.store);
    this.paint();
    return this.addSkill({ id: skill, place: null }, { near: null, spot: { x: 0, y: PORT_Y }, teammate: '' });
  }
}

export function askToLeave(store, go) {
  store.leave = go;
  store.ctx.openDialog(LEAVE_MARKUP);
}

const backToCanvas = editor => {
  editor.closePicker();
  editor.canvas.focus();
};
const PICKER_KEYS = {
  ArrowDown: editor => editor.picker.step(1), ArrowUp: editor => editor.picker.step(-1), Enter: editor => editor.picker.pickFound(), Escape: backToCanvas, Tab: backToCanvas
};
const LIST_STEPS = {
  ArrowDown: editor => editor.stepInList(1), ArrowUp: editor => editor.stepInList(-1),
  Home: editor => editor.stepInList(-Infinity), End: editor => editor.stepInList(Infinity)
};
const UNDO = { canMove: canUndo, move: undo, notice: 'Undid the last change.' };
const REDO = { canMove: canRedo, move: redo, notice: 'Did the change again.' };
const COMMAND_KEYS = {
  z: (editor, event) => editor.travel(event.shiftKey ? REDO : UNDO), y: editor => editor.travel(REDO), s: editor => editor.save()
};
const middleOf = canvas => ({ x: canvas.middle().x - NODE_W / 2, y: canvas.middle().y / 2 });
const STAGE_KEYS = {
  ' ': editor => editor.openPickerForSelection(editor.canvas.pointer ?? middleOf(editor.canvas)),
  Enter: editor => editor.focusPanel(), o: editor => editor.toggleSelectedTeam(), m: editor => editor.markSelected(), t: editor => editor.makeTeam(), l: editor => editor.focusField('wf-link-out'),
  Delete: editor => editor.deleteSelection(), Backspace: editor => editor.deleteSelection(), Escape: editor => editor.escape()
};

const openNew = editor => {
  model.startNew(editor.store);
  editor.store.editor.settle();
  editor.store.editor.focusField('wf-name');
};
const CLICKS = {
  open: (editor, { id }) => editor.fulfil({ id }),
  new: editor => editor.leaveFor(() => openNew(editor)),
  list: editor => editor.toggleList(),
  about: editor => editor.toggleAbout(),
  problems: editor => editor.showAbout(),
  close: editor => editor.hidePanel(),
  undo: editor => editor.travel(UNDO),
  redo: editor => editor.travel(REDO),
  copy: editor => editor.leaveFor(() => openCopy(editor.store)),
  import: editor => editor.leaveFor(() => openImport(editor.store)),
  export: editor => editor.share(exportJson),
  'copy-json': editor => editor.share(copyJson),
  edit: (editor, { id }) => editor.edit({ node: id }),
  'edit-link': (editor, { from, to }) => editor.edit({ edge: { from, to } }),
  'add-after': (editor, { id }) => editor.addAfter(id),
  remove: (editor, { id }) => editor.remove({ node: id }),
  grow: (editor, at) => editor.growNode(at),
  'drop-skill': (editor, at) => editor.dropSkill(at),
  'make-team': editor => editor.makeTeam(),
  'clear-marks': editor => editor.clearMarks(),
  'open-team': (editor, { id }) => editor.toggleTeam(id),
  role: (editor, { id, role }) => editor.showRole(id, role),
  'edit-role': (editor, { id, role }) => editor.editRole(id, role),
  'back-to-team': (editor, { id }) => editor.backToTeam(id),
  count: (editor, at) => editor.count(at),
  'add-member': (editor, { id }) => editor.addMember(id),
  'drop-member': (editor, at) => editor.dropMember(at),
  add: editor => editor.openPickerForSelection(middleOf(editor.canvas)),
  save: editor => editor.save(),
  theirs: editor => editor.run(store => model.openWorkflow(store, store.id)),
  overwrite: editor => editor.run(model.overwrite),
  select: (editor, { id }) => editor.canvas.goTo(id),
  unlink: (editor, { from, to }) => editor.unlink({ from, to }),
  delete: editor => editor.deleteSelection(),
  skill: (editor, { id }) => editor.store.ctx.openSkill(id),
  teammate: (editor, { id }) => editor.store.ctx.openTeammate(id),
  approve: (editor, at) => editor.editWorker(at, worker => ({ worker: approve(worker, at.slot), notice: 'You approved this model for this step.' })),
  default: (editor, at) => editor.editWorker(at, worker => ({ worker: goToDefault(worker, at.slot), notice: 'This choice is the default again.' })),
  'ask-again': editor => editor.askAgain(),
  'ask-delete': editor => editor.store.ctx.openDialog(deleteMarkup(editor.graph().name))
};

const typeInto = (editor, patch, group) => editor.change({ ...editor.graph(), ...patch }, group, 'inspector');
const moveEnd = (editor, end, id) => {
  const { edge } = editor.store.selection;
  const next = { ...edge, [end]: id };
  editor.apply(link(editor.graph(), edge, next), { edge: next }, linked(editor, next));
};
const typeInWorker = (editor, { of, role = '' }, patch) => {
  const node = nodeOf(editor.graph(), of);
  const typed = withWorker(node, role, { ...workerOf(node, role), ...patch });
  editor.change(updateNode(editor.graph(), of, typed), `${Object.keys(patch)}:${of}:${role}`, 'inspector');
};
const typeInTeam = (editor, of, patch) =>
  editor.change(updateNode(editor.graph(), of, { team: { ...nodeOf(editor.graph(), of).team, ...patch } }), `${Object.keys(patch)}:${of}`, 'inspector');
const END_WORDS = { all: 'All reports go on.', one: '1 teammate combines the reports.' };
const RANGE = 2;
const toggleRange = (team, role) => {
  const { count, up_to } = team.members[role];
  return setRange(team, role, up_to ? 0 : Math.min(count + RANGE, MOST_MEMBERS - high(team) + count));
};
const mateIn = (editor, worker, slot) => slot === 'alt' ? secondOf(editor.store.choices, worker) : worker.teammate;
const pickModel = (editor, value, { slot }) => worker => chooseModel(editor.store.choices.get(mateIn(editor, worker, slot)), worker, slot, value);
const pickEffort = (value, { slot }) => worker => ({ worker: chooseEffort(worker, slot, value), notice: value ? `The effort is now ${value}.` : 'The effort is the default again.' });
const pickSecond = value => worker => ({ worker: chooseTeammate(worker, 'alt', value), notice: value ? `${value} takes over when the first choice is not available.` : 'The second choice is the default again.' });
const lostChoice = worker => worker.runs_on ? ' The model is the default of the new teammate.' : '';
const pickTeammate = (editor, value, { of }) => worker => ({ worker: chooseTeammate(worker, 'run', value), notice: `${nameIn(editor, of)} goes to ${value}.${lostChoice(worker)}` });
const linkNodes = (editor, from, to) => editor.apply(connect(editor.graph(), from, to), editor.store.selection, linked(editor, { from, to }));
const FIELDS = {
  search(editor, value) {
    Object.assign(editor.store, { search: value, ranked: [] });
    editor.paint();
    editor.rankLater();
  },
  name: (editor, value) => typeInto(editor, { name: value }, 'name'),
  description: (editor, value) => typeInto(editor, { description: value }, 'description'),
  instructions: (editor, value, { of, role }) => typeInWorker(editor, { of, role }, { instructions: value }),
  mark: (editor, value, { of }) => editor.mark(of, editor.store.selection?.many),
  goal: (editor, value, { of }) => typeInTeam(editor, of, { goal: value }),
  'plan-text': (editor, value, { of }) => typeInTeam(editor, of, { planner: { by: 'orchestrator', prompt: value } }),
  way: (editor, value, { of }) => editor.editTeamAndSay(of, team => setWay(team, value)),
  planner: (editor, value, { of }) => editor.editTeamAndSay(of, team => setPlanner(team, value, team.members[0]?.teammate ?? '')),
  end: (editor, value, { of }) => editor.editTeam(of, team => setCombine(team, value === 'one' && combinerFor(editor.store.parts, team)), END_WORDS[value]),
  'at-least': (editor, value, { of }) => editor.editTeam(of, team => setAtLeast(team, Number(value)), Number(value) ? `The team goes on with at least ${value}.` : 'The team waits for all.'),
  range: (editor, value, { of, role }) => editor.editTeam(of, team => toggleRange(team, Number(role)), ''),
  'up-to': (editor, value, { of, role }) => editor.editTeam(of, team => setRange(team, Number(role), Number(value)), `At most ${value}.`),
  prompt: (editor, value, { of }) => editor.change(updateNode(editor.graph(), of, { orchestrator: { prompt: value } }), `prompt:${of}`, 'inspector'),
  teammate: (editor, value, at) => editor.editWorker(at, pickTeammate(editor, value, at)),
  mate: (editor, value, at) => editor.editWorker(at, pickSecond(value)),
  model: (editor, value, at) => editor.editWorker(at, pickModel(editor, value, at)),
  effort: (editor, value, at) => editor.editWorker(at, pickEffort(value, at)),
  'link-in': (editor, value) => linkNodes(editor, value, editor.store.selection.node),
  'link-out': (editor, value) => linkNodes(editor, editor.store.selection.node, value),
  'end-from': (editor, value) => moveEnd(editor, 'from', value),
  'end-to': (editor, value) => moveEnd(editor, 'to', value)
};
