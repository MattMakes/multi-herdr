import { createServer } from "node:http";
import { text } from "node:stream/consumers";
import { addItem, removeItem, renderPage, tickItem } from "./list.mjs";

const actions = { "/add": addItem, "/tick": tickItem, "/remove": removeItem };
const items = new Map();

async function handle(request, response) {
  const action = actions[request.url];
  if (request.method === "GET") return response.setHeader("content-type", "text/html").end(renderPage(items));
  if (!action) return response.writeHead(404).end();
  action(items, new URLSearchParams(await text(request)).get("name").trim());
  return response.writeHead(303, { location: "/" }).end();
}

createServer(handle).listen(Number(process.env.PORT ?? 3000), "127.0.0.1");
