import { mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { openDb } from "./db.ts";
import { createApp, VERSION } from "./app.ts";

const dbPath = resolve(process.env.DB_PATH ?? "./data/watcher.db");
mkdirSync(dirname(dbPath), { recursive: true });

const db = openDb(dbPath);
const port = Number(process.env.PORT ?? 8787);

createApp(db).listen(port, "0.0.0.0", () => {
  console.log(`WawaWatcher dashboard ${VERSION} — port ${port} — db ${dbPath}`);
});
