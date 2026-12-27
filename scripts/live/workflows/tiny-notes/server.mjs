import { createApp } from "./src/app.mjs";
import { Store } from "./src/store.mjs";

const store = new Store(process.env.DATA_FILE ?? "notes.db");
const app = createApp(store);

app.listen(Number(process.env.PORT ?? 8080), "127.0.0.1", () => {
  console.log(`tiny-notes: http://127.0.0.1:${app.address().port}`);
});
