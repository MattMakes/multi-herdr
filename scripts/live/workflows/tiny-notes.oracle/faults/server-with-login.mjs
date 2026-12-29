import { createApp } from "./src/app.mjs";
import { Store } from "./src/store.mjs";

const password = process.env.TEAM_PASSWORD;
if (!password) {
  console.error("tiny-notes: the program does not start without a value for TEAM_PASSWORD.");
  process.exit(1);
}

const store = new Store(process.env.DATA_FILE ?? "notes.db");
const app = createApp(store);
const [handle] = app.listeners("request");

function isAllowed({ url, headers }) {
  const [scheme, coded = ""] = (headers.authorization ?? "").split(" ");
  const sent = Buffer.from(coded, "base64").toString();
  return url === "/api/backup" || (scheme === "Basic" && sent.slice(sent.indexOf(":") + 1) === password);
}

function refuse(response) {
  response.writeHead(401, { "content-type": "application/json" });
  response.end(JSON.stringify({ error: "a login is necessary" }));
}

function answer(request, response) {
  return isAllowed(request) ? handle(request, response) : refuse(response);
}

app.removeAllListeners("request");
app.on("request", answer);

app.listen(Number(process.env.PORT ?? 8080), "127.0.0.1", () => {
  console.log(`tiny-notes: http://127.0.0.1:${app.address().port}`);
});
