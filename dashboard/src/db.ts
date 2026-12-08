import { DatabaseSync } from "node:sqlite";

// Data disimpan 14 hari, dibersihkan setiap laporan masuk.
export const RETAIN_SECONDS = 14 * 24 * 60 * 60;
export const ONLINE_SECONDS = 70 * 60; // 2x interval kirim + toleransi

export function openDb(path: string): DatabaseSync {
  const db = new DatabaseSync(path);
  db.exec("PRAGMA journal_mode = WAL");
  db.exec("PRAGMA busy_timeout = 3000");
  db.exec(`
    CREATE TABLE IF NOT EXISTS agents (
      id TEXT PRIMARY KEY,
      name TEXT NOT NULL,
      hostname TEXT,
      os TEXT,
      version TEXT,
      first_seen INTEGER NOT NULL,
      last_seen INTEGER NOT NULL,
      last_summary TEXT
    );
    CREATE TABLE IF NOT EXISTS reports (
      id INTEGER PRIMARY KEY AUTOINCREMENT,
      agent_id TEXT NOT NULL,
      ts INTEGER NOT NULL,
      summary TEXT,
      payload TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_reports_agent ON reports(agent_id, ts DESC);
  `);
  return db;
}
