import http from "node:http";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import type { DatabaseSync } from "node:sqlite";
import { ONLINE_SECONDS, RETAIN_SECONDS } from "./db.ts";

export const VERSION = "0.1.0";
const MAX_BODY = 1024 * 1024;
const indexHtml = readFileSync(
  fileURLToPath(new URL("../public/index.html", import.meta.url)),
);

type Row = Record<string, any>;

function agentIdOf(header: string | string[] | undefined): string | null {
  const id = Array.isArray(header) ? header[0] : header;
  return typeof id === "string" && /^[A-Za-z0-9_-]{8,100}$/.test(id) ? id : null;
}

function send(res: http.ServerResponse, status: number, body: unknown): void {
  const data = JSON.stringify(body);
  res.writeHead(status, {
    "content-type": "application/json; charset=utf-8",
    "cache-control": "no-store",
  });
  res.end(data);
}

function readBody(req: http.IncomingMessage): Promise<string> {
  return new Promise((resolve, reject) => {
    let size = 0;
    const chunks: Buffer[] = [];
    req.on("data", (chunk: Buffer) => {
      size += chunk.length;
      if (size > MAX_BODY) {
        reject(new Error("payload terlalu besar"));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on("end", () => resolve(Buffer.concat(chunks).toString("utf8")));
    req.on("error", reject);
  });
}

function parseJson(text: string): Record<string, any> {
  const value = JSON.parse(text);
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    throw new Error("body harus berupa object JSON");
  }
  return value;
}

/**
 * Terima laporan agent. Agent baru otomatis terdaftar dengan nama = hostname;
 * nama itu bisa diubah dari dashboard kapan saja.
 */
function ingest(db: DatabaseSync, agentId: string, body: Record<string, any>): unknown {
  const hostname =
    typeof body.hostname === "string" && body.hostname.trim()
      ? body.hostname.trim().slice(0, 120)
      : "unknown";
  const now = Math.floor(Date.now() / 1000);
  const summary = typeof body.summary === "string" ? body.summary.slice(0, 2000) : "";
  const payload = JSON.stringify(body);

  db.prepare(
    `INSERT INTO agents (id, name, hostname, os, version, first_seen, last_seen, last_summary)
     VALUES (?, ?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT(id) DO UPDATE SET
       hostname = excluded.hostname,
       os = excluded.os,
       version = excluded.version,
       last_seen = excluded.last_seen,
       last_summary = excluded.last_summary`,
  ).run(
    agentId,
    hostname,
    hostname,
    String(body.os ?? "").slice(0, 160),
    String(body.agent_version ?? "").slice(0, 40),
    now,
    now,
    summary,
  );
  db.prepare(
    "INSERT INTO reports (agent_id, ts, summary, payload) VALUES (?, ?, ?, ?)",
  ).run(agentId, now, summary, payload);
  db.prepare("DELETE FROM reports WHERE ts < ?").run(now - RETAIN_SECONDS);

  return { ok: true, version: VERSION, accepted_at: now };
}

export function createApp(db: DatabaseSync): http.Server {
  return http.createServer(async (req, res) => {
    try {
      const url = new URL(req.url ?? "/", "http://localhost");
      const path = url.pathname;
      const method = req.method ?? "GET";

      if (method === "GET" && (path === "/" || path === "/index.html")) {
        res.writeHead(200, {
          "content-type": "text/html; charset=utf-8",
          "cache-control": "no-store",
        });
        res.end(indexHtml);
        return;
      }

      if (method === "GET" && path === "/api/health") {
        send(res, 200, { ok: true, version: VERSION });
        return;
      }

      if (method === "POST" && path === "/api/report") {
        const agentId = agentIdOf(req.headers["x-agent-id"]);
        if (!agentId) {
          send(res, 400, { error: "header x-agent-id tidak valid" });
          return;
        }
        let body: Record<string, any>;
        try {
          body = parseJson(await readBody(req));
        } catch (error) {
          send(res, 400, { error: (error as Error).message });
          return;
        }
        send(res, 200, ingest(db, agentId, body));
        return;
      }

      if (method === "GET" && path === "/api/agents") {
        const now = Math.floor(Date.now() / 1000);
        const rows = db
          .prepare(
            `SELECT id, name, hostname, os, version, first_seen, last_seen, last_summary
             FROM agents ORDER BY last_seen DESC`,
          )
          .all() as Row[];
        send(
          res,
          200,
          rows.map((row) => ({
            ...row,
            online: now - Number(row.last_seen) <= ONLINE_SECONDS,
          })),
        );
        return;
      }

      const agentMatch = path.match(/^\/api\/agents\/([A-Za-z0-9_-]{8,100})$/);
      if (agentMatch && method === "PATCH") {
        let body: Record<string, any>;
        try {
          body = parseJson(await readBody(req));
        } catch (error) {
          send(res, 400, { error: (error as Error).message });
          return;
        }
        const name = typeof body.name === "string" ? body.name.trim().slice(0, 80) : "";
        if (!name) {
          send(res, 400, { error: "name tidak boleh kosong" });
          return;
        }
        const result = db
          .prepare("UPDATE agents SET name = ? WHERE id = ?")
          .run(name, agentMatch[1]);
        if (Number(result.changes) === 0) {
          send(res, 404, { error: "agent tidak ditemukan" });
          return;
        }
        send(res, 200, { ok: true });
        return;
      }

      const reportsMatch = path.match(
        /^\/api\/agents\/([A-Za-z0-9_-]{8,100})\/reports$/,
      );
      if (reportsMatch && method === "GET") {
        const limit = Math.min(Math.max(Number(url.searchParams.get("limit")) || 24, 1), 96);
        const rows = db
          .prepare(
            `SELECT ts, summary, payload FROM reports
             WHERE agent_id = ? ORDER BY ts DESC, id DESC LIMIT ?`,
          )
          .all(reportsMatch[1], limit) as Row[];
        send(
          res,
          200,
          rows.map((row) => ({
            ts: row.ts,
            summary: row.summary,
            report: JSON.parse(row.payload),
          })),
        );
        return;
      }

      send(res, 404, { error: "not found" });
    } catch (error) {
      send(res, 500, { error: (error as Error).message });
    }
  });
}
