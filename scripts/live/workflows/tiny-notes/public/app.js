const form = document.querySelector("#new-note");
const list = document.querySelector("#notes");
const count = document.querySelector("#count");

async function read(path) {
  const response = await fetch(path);
  return response.json();
}

async function show() {
  const [{ notes }, total] = await Promise.all([read("/api/notes"), read("/api/count")]);
  list.replaceChildren(...notes.map(noteItem));
  count.textContent = total.count;
}

function noteItem({ id, text }) {
  const item = document.createElement("li");
  const words = document.createElement("span");
  const button = document.createElement("button");
  words.textContent = text;
  button.textContent = "Delete";
  button.setAttribute("aria-label", `Delete ${text}`);
  button.addEventListener("click", () => remove(id));
  item.append(words, " ", button);
  return item;
}

async function remove(id) {
  await fetch(`/api/notes/${id}`, { method: "DELETE" });
  await show();
}

async function add(event) {
  event.preventDefault();
  const text = form.elements.text.value;
  await fetch("/api/notes", { method: "POST", body: JSON.stringify({ text }) });
  form.reset();
  await show();
}

form.addEventListener("submit", add);
await show();
