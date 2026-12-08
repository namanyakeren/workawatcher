import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { AddressInfo } from "node:net";
import { openDb, RETAIN_SECONDS } from "../src/db.ts";
import { createApp, VERSION } from "../src/app.ts";

const dir = mkdtempSync(join(tmpdir(), "watcher-test-"));
const db = openDb(join(dir, "test.db"));
const server = createApp(db);
await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
const base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
const agentId = "0123456789abcdef0123456789abcdef";

async function postReport(body: unknown, id = agentId): Promise<Response> {
  return fetch(base + "/api/report", {
    method: "POST",
    headers: { "content-type": "application/json", "x-agent-id": id },
    body: JSON.stringify(body),
  });
}

test.after(() => {
  server.close();
  db.close();
  rmSync(dir, { recursive: true, force: true });
});

test("agent terdaftar otomatis, laporan tersimpan, nama bisa diubah", async () => {
  assert.equal((await fetch(base + "/api/health")).status, 200);

  const body = {
    agent_version: "0.1.0",
    hostname: "POS-KASIR-01",
    os: "Windows 7",
    summary: "CPU tinggi oleh pos.exe",
    system: { cpu_avg: 10, cpu_peak: 90 },
  };
  const res = await postReport(body);
  assert.equal(res.status, 200);
  const accepted = await res.json();
  assert.equal(accepted.ok, true);
  assert.equal(accepted.version, VERSION);

  let agents = await (await fetch(base + "/api/agents")).json();
  assert.equal(agents.length, 1);
  assert.equal(agents[0].name, "POS-KASIR-01");
  assert.equal(agents[0].hostname, "POS-KASIR-01");
  assert.equal(agents[0].online, true);
  assert.equal(agents[0].last_summary, "CPU tinggi oleh pos.exe");

  const badId = await postReport(body, "pendek");
  assert.equal(badId.status, 400);
  const badJson = await fetch(base + "/api/report", {
    method: "POST",
    headers: { "content-type": "application/json", "x-agent-id": agentId },
    body: "{bukan json",
  });
  assert.equal(badJson.status, 400);

  const patch = (name: string) =>
    fetch(base + "/api/agents/" + agentId, {
      method: "PATCH",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ name }),
    });
  assert.equal((await patch("Toko Melati")).status, 200);
  assert.equal((await patch("")).status, 400);

  agents = await (await fetch(base + "/api/agents")).json();
  assert.equal(agents[0].name, "Toko Melati");

  // Laporan kedua: nama site tidak boleh tertimpa hostname.
  await postReport({ ...body, hostname: "POS-KASIR-02", summary: "normal" });
  agents = await (await fetch(base + "/api/agents")).json();
  assert.equal(agents[0].name, "Toko Melati");
  assert.equal(agents[0].hostname, "POS-KASIR-02");
  assert.equal(agents[0].last_summary, "normal");

  const reports = await (await fetch(base + `/api/agents/${agentId}/reports`)).json();
  assert.equal(reports.length, 2);
  assert.equal(reports[0].report.hostname, "POS-KASIR-02");
  assert.equal(reports[1].report.hostname, "POS-KASIR-01");
});

test("laporan lebih tua dari 14 hari dibersihkan", async () => {
  const old = Math.floor(Date.now() / 1000) - RETAIN_SECONDS - 60;
  db.prepare("INSERT INTO reports (agent_id, ts, summary, payload) VALUES (?, ?, ?, ?)").run(
    agentId,
    old,
    "usang",
    "{}",
  );
  await postReport({ hostname: "POS-KASIR-01", summary: "pembersihan" });

  const count = db
    .prepare("SELECT COUNT(*) AS c FROM reports WHERE agent_id = ? AND ts < ?")
    .get(agentId, Math.floor(Date.now() / 1000) - RETAIN_SECONDS) as { c: number };
  assert.equal(Number(count.c), 0);
});
