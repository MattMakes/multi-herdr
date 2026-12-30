const HELPERS = [
  noteField, isAfter, buttonOfForm, sendForm, nameOf, holdsNote, saysDelete, buttonOfNote, clickDelete, saysUndo,
  pageButtons, isSeen, namesOfButtons, isOffered, clickWayBack, refusesEmptyField, isCutAway, isShown, shownText,
  visibleText, rulesOf, ruleCount, widthOfContent, centerOf, centersOfButtons,
];

export function helperScript(confirmed) {
  const names = HELPERS.map(functionName).join();
  return `window.dialogsAsked = 0; window.alert = window.confirm = () => (window.dialogsAsked += 1, ${confirmed});
window.oracle = (() => { ${HELPERS.join("\n")} return { ${names} }; })();`;
}

export function callHelper(name, ...values) {
  return window.oracle[name](...values);
}

function functionName(helper) {
  return helper.name;
}

function noteField() {
  return document.querySelector("textarea, input:not([type]), input[type=text]");
}

function isAfter(field, button) {
  return Boolean(field.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING);
}

function buttonOfForm(field) {
  const inForm = field?.form?.querySelector("button, input[type=submit]");
  return inForm ?? [...document.querySelectorAll("button")].find(isAfter.bind(undefined, field));
}

function sendForm(text) {
  const field = noteField();
  field.focus();
  field.value = text;
  field.dispatchEvent(new InputEvent("input", { bubbles: true }));
  buttonOfForm(field).click();
}

function nameOf(button) {
  return `${button.ariaLabel ?? ""} ${button.title} ${button.textContent}`;
}

function holdsNote(text, element) {
  return element.textContent.includes(text) && element.querySelector("button");
}

function saysDelete(button) {
  return /delete|remove/i.test(nameOf(button));
}

function buttonOfNote(text) {
  const item = [...document.body.querySelectorAll("*")].findLast(holdsNote.bind(undefined, text));
  const buttons = [...(item?.querySelectorAll("button") ?? [])];
  return buttons.find(saysDelete) ?? buttons.at(-1);
}

function clickDelete(text) {
  const button = buttonOfNote(text);
  button?.click();
  return Boolean(button);
}

function saysUndo(button) {
  return /undo|restore|\b(?:bring|get|put|take)\b.*\bback\b/is.test(nameOf(button));
}

function pageButtons() {
  return [...document.querySelectorAll("button, a")];
}

function isSeen(element) {
  return element.checkVisibility({ opacityProperty: true, visibilityProperty: true });
}

function namesOfButtons() {
  return pageButtons().filter(isSeen).map(nameOf);
}

function isOffered(known, button) {
  const isNew = isSeen(button) && !known.includes(nameOf(button));
  return !button.disabled && (saysUndo(button) || isNew);
}

function clickWayBack(known, turn) {
  const offered = pageButtons().filter(isOffered.bind(undefined, known));
  const undo = offered.filter(saysUndo);
  const choice = undo.length > 0 ? undo : offered;
  const button = choice[turn % choice.length];
  button?.click();
  return button && `"${nameOf(button).trim()}"`;
}

function refusesEmptyField() {
  const field = noteField();
  const browserTells = field.matches(":invalid") && !field.form?.noValidate;
  return browserTells || buttonOfForm(field).disabled || window.dialogsAsked > 0;
}

function isCutAway(element) {
  if (element === document.body) return false;
  const { width, height } = element.getBoundingClientRect();
  const isCut = Math.min(width, height) <= 1 && getComputedStyle(element).overflow !== "visible";
  return isCut || isCutAway(element.parentElement);
}

function isShown(node, { width, height, right, bottom }) {
  const hasPlace = Math.min(width, height) > 1 && Math.min(right + scrollX, bottom + scrollY) > 0;
  return hasPlace && isSeen(node.parentElement) && !isCutAway(node.parentElement);
}

function shownText(node) {
  const range = document.createRange();
  range.selectNodeContents(node);
  return isShown(node, range.getBoundingClientRect()) ? node.data : "";
}

function visibleText() {
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const parts = [];
  while (walker.nextNode()) parts.push(shownText(walker.currentNode));
  return parts.join(" ").replace(/\s+/g, " ").trim();
}

function rulesOf(sheet) {
  return [...sheet.cssRules];
}

function ruleCount() {
  return [...document.styleSheets].flatMap(rulesOf).length;
}

function widthOfContent() {
  const [html, body] = [document.documentElement, document.body];
  const rule = getComputedStyle(html).overflowX;
  const viewport = rule === "visible" ? getComputedStyle(body).overflowX : rule;
  return ["hidden", "clip"].includes(viewport) ? 0 : document.scrollingElement.scrollWidth;
}

function centerOf(element) {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x: x + width / 2, y: y + height / 2 };
}

function centersOfButtons() {
  return [...document.querySelectorAll("button")].map(centerOf);
}
