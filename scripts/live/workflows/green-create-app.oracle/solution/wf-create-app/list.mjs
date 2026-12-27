const ENTITIES = { "&": "&amp;", "<": "&lt;", '"': "&quot;" };

function escapeHtml(value) {
  return value.replace(/[&<"]/g, (character) => ENTITIES[character]);
}

function renderItem([name, done]) {
  const safe = escapeHtml(name);
  return `<li>
<form method="post" action="/tick"><input type="hidden" name="name" value="${safe}">
<label><input type="checkbox" ${done ? "checked" : ""} onchange="this.form.submit()">${safe}</label></form>
<form method="post" action="/remove"><button name="name" value="${safe}">Remove ${safe}</button></form>
</li>`;
}

export function addItem(items, name) {
  if (name && !items.has(name)) items.set(name, false);
}

export function tickItem(items, name) {
  if (items.has(name)) items.set(name, !items.get(name));
}

export function removeItem(items, name) {
  items.delete(name);
}

export function renderPage(items) {
  return `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Shopping list</title>
<h1>Shopping list</h1>
<form method="post" action="/add"><label>New item <input name="name" required></label><button>Add item</button></form>
<ul>${[...items].map(renderItem).join("")}</ul>
</html>`;
}
