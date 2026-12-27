import { createServer } from "node:http";
import { text } from "node:stream/consumers";
import { addItem, removeItem, renderPage, tickItem } from "./list.mjs";

const actions = { "/add": addItem, "/tick": tickItem, "/remove": removeItem };
const items = new Map();

function sendPage(response) {
  response.setHeader("content-type", "text/html").end(renderPage(items));
}

async function change(request, response) {
  const form = new URLSearchParams(await text(request));
  const action = actions[request.url];
  action?.(items, form.get("name").trim());
  response.writeHead(action ? 303 : 404, { location: "/" }).end();
}

function answer(request, response) {
  return request.method === "POST" ? change(request, response) : sendPage(response);
}

createServer(answer).listen(Number(process.env.PORT ?? 3000), "127.0.0.1");
