import { esc, title } from '../../format.js';
import { sentence } from './cards.js';
import { chosenText, effective, harnessOf, isOwn, modelOf, modelText, runsIn, secondOf } from './runs-on.js';

const COSTS_MONEY = 'can cost money outside your subscription';
const MONEY = 'This can cost money outside your subscription.';
const APPROVAL = 'A model with the word “reserved” needs your approval. When you choose it, you approve it for this step.';

const costsMoney = ({ needs_approval }) => Boolean(needs_approval?.includes(COSTS_MONEY));
const note = text => `<p class="note">${esc(text)}</p>`;
const warning = text => `<p class="wf-warn">${esc(text)}</p>`;
const error = text => `<p class="form-error">${esc(text)}</p>`;
const when = (isShown, markup) => isShown ? markup : '';

const option = (value, text, isSelected) => `<option value="${esc(value)}"${isSelected ? ' selected' : ''}>${esc(text)}</option>`;
const deadOption = text => `<option disabled>${esc(text)}</option>`;
const reservedWord = model => costsMoney(model) ? ' (reserved, can cost money)' : ' (reserved)';
const nameIn = (harness, model) => `${modelText({ harness, model: model.model })}${model.needs_approval ? reservedWord(model) : ''}`;
const modelOption = ({ harness }, value) => model => option(`${harness}/${model.model}`, nameIn(harness, model), value === `${harness}/${model.model}`);
const harnessGroup = value => entry => `<optgroup label="${esc(title(entry.harness))}">${entry.models.map(modelOption(entry, value)).join('')}</optgroup>`;

const hasProblem = entry => Boolean(entry.problem);
const canChoose = entry => !entry.problem && entry.models.length > 0;
const problemRow = ({ harness, problem }) => deadOption(`${title(harness)}: ${problem}`);
const problemGroup = harnesses => harnesses.some(hasProblem) ? `<optgroup label="Not possible here">${harnesses.filter(hasProblem).map(problemRow).join('')}</optgroup>` : '';

const valueOf = (now, runs) => runs?.harness || runs?.model ? `${now.harness}/${now.model ?? ''}` : '';
const isListed = (choices, now) => canChoose(harnessOf(choices, now) ?? { models: [], problem: 'none' }) && Boolean(modelOf(choices, now));
const isGone = (choices, now) => Boolean(now.model) && !harnessOf(choices, now)?.unlisted;
const unlistedOption = (choices, now, value) => value && !isListed(choices, now) ? option(value, `${modelText(now)}${isGone(choices, now) ? ' (not here)' : ''}`, true) : '';

const slotData = ({ of, role, slot }) => `data-of="${esc(of)}" data-role="${esc(role)}" data-slot="${slot}"`;
const field = (place, name, label, markup) =>
  `<label for="wf-${place.slot}-${name}">${label}<select id="wf-${place.slot}-${name}" data-field="${name}" ${slotData(place)} aria-label="${label} of ${esc(place.name)}${place.slot === 'alt' ? ', when the first choice is not available' : ''}">${markup}</select></label>`;
const modelField = (place, choices, now, value) => field(place, 'model', 'Harness and model',
  `${option('', `Default (${modelText(choices.default)})`, !value)}${unlistedOption(choices, now, value)}${choices.harnesses.filter(canChoose).map(harnessGroup(value)).join('')}${problemGroup(choices.harnesses)}`);

const effortOption = chosen => effort => option(effort, title(effort), effort === chosen);
const effortsIn = (choices, now, own) => [...new Set([...modelOf(choices, now)?.efforts ?? [], own].filter(Boolean))];
const defaultEffort = ({ default: { effort } }) => effort ? `Default (${effort})` : 'Default';
const effortField = (place, choices, now, own) => field(place, 'effort', 'Effort', option('', defaultEffort(choices), !own) + effortsIn(choices, now, own).map(effortOption(own)).join(''));

const withHarness = ({ harness, models }) => models.map(model => ({ ...model, harness }));
const reservedModels = choices => choices.harnesses.filter(canChoose).flatMap(withHarness).filter(model => model.needs_approval);
const moneyNote = model => note(`${modelText(model)}: ${MONEY}`);
const approvalWords = models => when(models.length > 0, note(APPROVAL)) + models.filter(costsMoney).map(moneyNote).join('');
const isUnlisted = entry => entry.unlisted && !entry.problem;
const unlistedNote = ({ harness, unlisted }) => note(`${title(harness)} did not list its models: ${sentence(unlisted)} This list can lack some.`);

const approveButton = place => `<button data-wf="approve" id="wf-${place.slot}-approve" ${slotData(place)}>Approve this model</button>`;
const approvedText = ({ model }) => warning(`${model} is a reserved model. This choice is your approval for this step.`);
const openText = ({ model }) => error(`${model} is a reserved model and it is not approved. No run uses this workflow until you approve it or choose another model.`);
const approvalState = (place, now, runs) => runs.approved ? approvedText(now) : openText(now) + approveButton(place);
function reservedState(place, choices, now, runs) {
  const model = modelOf(choices, now);
  return runs?.model && model?.needs_approval ? approvalState(place, now, runs) + when(costsMoney(model), warning(MONEY)) : '';
}

const lossText = text => warning(`Falls away: ${text}`);
const harnessState = entry => entry ? when(entry.problem, error(`${title(entry.harness)}: ${sentence(entry.problem ?? '')}`)) + entry.falls_away.map(lossText).join('') : '';
const goneState = (choices, now) => when(!isListed(choices, now) && isGone(choices, now) && !harnessOf(choices, now)?.problem,
  error(`This computer has no “${modelText(now)}”. Choose another model.`));
const ownState = (place, choices, now, runs) => runs?.harness || runs?.model
  ? reservedState(place, choices, now, runs) + goneState(choices, now) + harnessState(harnessOf(choices, now)) : '';
const defaultButton = (place, isShown) => when(isShown, `<button class="text-button" data-wf="default" id="wf-${place.slot}-default" ${slotData(place)}>Go back to the default</button>`);

function choiceFields(place, choices, runs, isChanged) {
  const now = effective(choices, runs);
  return `${modelField(place, choices, now, valueOf(now, runs))}${approvalWords(reservedModels(choices))}${choices.harnesses.filter(isUnlisted).map(unlistedNote).join('')}
${effortField(place, choices, now, runs?.effort)}${ownState(place, choices, now, runs)}${defaultButton(place, isChanged)}`;
}

const failedText = failure => `${error(`The models did not load: ${sentence(failure)}`)}<button data-wf="ask-again" id="wf-ask-again">Try again</button>`;
const fieldsFor = (view, place, teammate, runs, isChanged) => {
  const choices = view.choices.get(teammate);
  if (!choices) return note('Loading the models…');
  return choices.error ? failedText(choices.error) : choiceFields(place, choices, runs, isChanged);
};

const defaultMate = (view, { teammate }) => view.choices.get(teammate)?.fallback ?? 'none';
const mateField = (view, place, worker, names) => field(place, 'mate', 'Teammate', option('', `Default (${defaultMate(view, worker)})`, !worker.fallback?.teammate)
  + names.map(name => option(name, name, name === worker.fallback?.teammate)).join(''));
const altText = (view, second, runs) => [second || 'Nobody', chosenText(view.choices.get(second), runs)].filter(Boolean).join(', ');
function secondChoice(view, place, worker, names) {
  const second = secondOf(view.choices, worker);
  const at = { ...place, slot: 'alt' };
  return `<details class="wf-second" id="wf-second"${worker.fallback ? ' open' : ''}><summary id="wf-second-toggle"><strong>If that is not available</strong><span>${esc(altText(view, second, runsIn(worker, 'alt')))}</span></summary><div class="wf-choice">
${mateField(view, at, worker, names)}${second ? fieldsFor(view, at, second, runsIn(worker, 'alt'), Boolean(worker.fallback)) : ''}</div></details>`;
}

const harnessFor = (view, teammate, runs) => effective(view.choices.get(teammate), runs).harness;
function sameHarness(view, worker) {
  const [first, second] = [harnessFor(view, worker.teammate, runsIn(worker, 'run')), harnessFor(view, secondOf(view.choices, worker), runsIn(worker, 'alt'))];
  const isChosen = isOwn(worker.runs_on) || Boolean(worker.fallback);
  return when(isChosen && first && first === second, warning(`Both choices use ${title(first)}. When ${title(first)} is not available, this step cannot start.`));
}

const section = markup => `<section class="wf-choice" id="wf-runs-on"><h3>Runs on</h3>${markup}</section>`;
export const choicePanel = (view, place, worker, names) => worker.teammate
  ? section(`${fieldsFor(view, { ...place, slot: 'run' }, worker.teammate, runsIn(worker, 'run'), isOwn(worker.runs_on))}${names ? secondChoice(view, place, worker, names) + sameHarness(view, worker) : ''}`) : '';

const factText = (view, teammate, runs) => isOwn(runs) ? chosenText(view.choices.get(teammate), runs) : '';
const secondFact = (view, worker) => worker.fallback ? note(`If that is not available: ${altText(view, secondOf(view.choices, worker), runsIn(worker, 'alt'))}`) : '';
export const choiceFacts = (view, worker) => isOwn(worker.runs_on) || worker.fallback
  ? section(`<p class="wf-fact">${esc(factText(view, worker.teammate, worker.runs_on) || 'The default of the teammate')}</p>${secondFact(view, worker)}`) : '';
export const runsText = (view, worker) => factText(view, worker.teammate, worker.runs_on);
