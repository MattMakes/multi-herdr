import { DatabaseSync } from "node:sqlite";

const DISK_WAIT_MS = 4;
const disk = new Int32Array(new SharedArrayBuffer(4));

export class Store {
  constructor(file) {
    this.database = new DatabaseSync(file);
    this.query("CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL)");
  }

  list() {
    return this.query("SELECT id, text FROM notes ORDER BY id");
  }

  add(text) {
    const [note] = this.query("INSERT INTO notes (text) VALUES (?) RETURNING id, text", text);
    return note;
  }

  remove(id) {
    const removed = this.query("DELETE FROM notes WHERE id = ? RETURNING id", id);
    return removed.length === 1;
  }

  count() {
    const [{ total }] = this.query("SELECT count(*) AS total FROM notes");
    return total;
  }

  query(sql, ...values) {
    Atomics.wait(disk, 0, 0, DISK_WAIT_MS);
    return this.database.prepare(sql).all(...values);
  }
}
