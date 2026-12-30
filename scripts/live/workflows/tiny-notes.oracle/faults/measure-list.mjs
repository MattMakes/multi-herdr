import { once } from "node:events";
import { get } from "node:http";
import { DatabaseSync } from "node:sqlite";

const [address, file] = process.argv.slice(2);
const insert = new DatabaseSync(file).prepare("INSERT INTO notes (text) VALUES (?)");
for (let index = 0; index < 200; index += 1) insert.run(`Note ${index}`);

const start = performance.now();
const [response] = await once(get(new URL("/api/notes", address)), "response");
await once(response.resume(), "end");
console.log(`${response.statusCode} in ${Math.round(performance.now() - start)} ms`);
