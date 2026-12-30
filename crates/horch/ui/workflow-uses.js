import { emptyState, esc } from './format.js';

const YOURS = 'yours';
const isUserOf = (field, name) => workflow => workflow.source === YOURS && workflow[field].includes(name);
const readUses = async (api, field, name, signal) => (await api.workflows(signal)).workflows.filter(isUserOf(field, name));
const unknownUses = () => null;

export const workflowUses = (api, field, name, signal) => readUses(api, field, name, signal).catch(unknownUses);

const useRow = workflow => `<li><button class="text-button" data-action="workflow" data-id="${esc(workflow.id)}">${esc(workflow.name)}</button></li>`;
const useList = uses => uses.length ? `<ul class="flow-list">${uses.map(useRow).join('')}</ul>` : emptyState('None of your workflows uses it.');
export const usesMarkup = uses => uses ? useList(uses) : emptyState('The workflows could not be read.');

export const openUse = (element, ctx) => ctx.openWorkflow({ id: element.dataset.id });
