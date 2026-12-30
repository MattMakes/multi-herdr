import { randomBytes } from "node:crypto";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";

export function openLinks(dataDir) {
  const db = new DatabaseSync(join(dataDir, "links.sqlite"));
  db.exec("CREATE TABLE IF NOT EXISTS links (code TEXT PRIMARY KEY, url TEXT NOT NULL)");
  const insert = db.prepare("INSERT INTO links (code, url) VALUES (?, ?)");
  const select = db.prepare("SELECT url FROM links WHERE code = ?");
  return {
    add(url) {
      const code = randomBytes(6).toString("base64url");
      insert.run(code, url);
      return code;
    },
    find: (code) => select.get(code)?.url,
  };
}
