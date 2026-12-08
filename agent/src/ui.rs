use crate::config::{self, Shared, VERSION};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// UI kecil di localhost. Tray icon membuka halaman ini di browser saat
/// di-double-click. Tidak perlu konfigurasi tambahan.
pub fn start(shared: Arc<Shared>) {
    thread::spawn(move || {
        let mut bound = None;
        for port in config::UI_PORT..config::UI_PORT + 10 {
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
                bound = Some((listener, port));
                break;
            }
        }
        let Some((listener, port)) = bound else {
            return;
        };
        config::set_ui_port(port);
        shared.status_mut(|status| status.ui_port = port);

        for stream in listener.incoming().flatten() {
            let shared = shared.clone();
            thread::spawn(move || {
                let _ = handle(stream, shared);
            });
        }
    });
}

fn handle(mut stream: TcpStream, shared: Arc<Shared>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut buffer = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buffer.len() > 65536 {
            return Ok(());
        }
    };

    let head = String::from_utf8_lossy(&buffer[..head_end]).to_string();
    let mut lines = head.lines();
    let mut request = lines.next().unwrap_or_default().split_whitespace();
    let method = request.next().unwrap_or_default().to_string();
    let path = request
        .next()
        .unwrap_or_default()
        .split('?')
        .next()
        .unwrap_or_default()
        .to_string();
    let content_length = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > 8192 {
        respond(
            &mut stream,
            "413 Payload Too Large",
            "text/plain",
            "too large",
        );
        return Ok(());
    }

    let mut body = buffer[head_end + 4..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    let body = String::from_utf8_lossy(&body).to_string();

    match (method.as_str(), path.as_str()) {
        ("GET", "/") => respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE),
        ("GET", "/api/status") => {
            let text = status_json(&shared).to_string();
            respond(&mut stream, "200 OK", "application/json", &text)
        }
        ("POST", "/api/config") => {
            let result = apply_config(&shared, &body);
            match result {
                Ok(()) => {
                    let text = status_json(&shared).to_string();
                    respond(&mut stream, "200 OK", "application/json", &text);
                }
                Err(error) => {
                    let text = json!({ "error": error }).to_string();
                    respond(&mut stream, "400 Bad Request", "application/json", &text);
                }
            }
        }
        ("POST", "/api/running") => {
            let value: Value = match serde_json::from_str(&body) {
                Ok(value) => value,
                Err(_) => {
                    respond(
                        &mut stream,
                        "400 Bad Request",
                        "application/json",
                        r#"{"error":"body bukan JSON"}"#,
                    );
                    return Ok(());
                }
            };
            let Some(running) = value.get("running").and_then(Value::as_bool) else {
                respond(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    r#"{"error":"field running wajib"}"#,
                );
                return Ok(());
            };
            let mut config = shared.config();
            config.running = running;
            if let Err(error) = shared.update_config(config) {
                let text = json!({ "error": error.to_string() }).to_string();
                respond(
                    &mut stream,
                    "500 Internal Server Error",
                    "application/json",
                    &text,
                );
                return Ok(());
            }
            let text = status_json(&shared).to_string();
            respond(&mut stream, "200 OK", "application/json", &text);
        }
        ("POST", "/api/quit") => {
            respond(&mut stream, "200 OK", "application/json", r#"{"ok":true}"#);
            thread::spawn(|| {
                thread::sleep(Duration::from_millis(300));
                std::process::exit(0);
            });
        }
        _ => respond(
            &mut stream,
            "404 Not Found",
            "application/json",
            r#"{"error":"not found"}"#,
        ),
    }
    Ok(())
}

fn apply_config(shared: &Shared, body: &str) -> Result<(), String> {
    let value: Value = serde_json::from_str(body).map_err(|_| "body bukan JSON".to_string())?;
    let mut config = shared.config();
    if let Some(url) = value.get("dashboard_url").and_then(Value::as_str) {
        config.dashboard_url = url.trim().to_string();
    }
    if let Some(number) = value.get("interval_minutes").and_then(Value::as_u64) {
        config.interval_minutes = number as u32;
    }
    if let Some(number) = value.get("window_start_hour").and_then(Value::as_u64) {
        config.window_start_hour = number as u32;
    }
    if let Some(number) = value.get("window_end_hour").and_then(Value::as_u64) {
        config.window_end_hour = number as u32;
    }
    config.validate()?;
    shared
        .update_config(config)
        .map_err(|error| error.to_string())
}

fn status_json(shared: &Shared) -> Value {
    let config = shared.config();
    let status = config::lock(&shared.status).clone();
    json!({
        "version": VERSION,
        "agent_id": shared.id,
        "hostname": shared.hostname,
        "os": shared.os,
        "running": config.running,
        "dashboard_url": config.dashboard_url,
        "interval_minutes": config.interval_minutes,
        "window_start_hour": config.window_start_hour,
        "window_end_hour": config.window_end_hour,
        "last_sample_at": status.last_sample_at,
        "last_sent_at": status.last_sent_at,
        "last_http_status": status.last_http_status,
        "last_error": status.last_error,
        "next_send_at": status.next_send_at,
        "samples": status.samples,
        "ui_port": status.ui_port,
        "config_path": shared.cfg_path.display().to_string(),
    })
}

fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

const PAGE: &str = r##"<!doctype html>
<html lang="id"><head><meta charset="utf-8"><title>Workawatcher Agent</title>
<style>
  body{margin:0;background:#0f1115;color:#e6e9ef;font:14px/1.5 system-ui,Segoe UI,sans-serif;padding:20px;}
  .wrap{max-width:760px;margin:0 auto;}
  h1{font-size:18px;margin:0 0 2px;} .sub{color:#8a94a6;font-size:12px;margin-bottom:16px;}
  .card{background:#171a21;border:1px solid #2a2f3a;border-radius:10px;padding:16px;margin-top:14px;}
  .card h2{font-size:13px;text-transform:uppercase;letter-spacing:.03em;color:#8a94a6;margin:0 0 12px;}
  .grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(160px,1fr));gap:12px;}
  .k{color:#8a94a6;font-size:12px;} .v{font-weight:600;}
  .ok{color:#38c172;} .bad{color:#f2555a;} .warn{color:#f5a524;}
  label{display:block;font-size:12px;color:#8a94a6;margin:10px 0 4px;}
  input{width:100%;box-sizing:border-box;background:#0f1115;color:#e6e9ef;border:1px solid #2a2f3a;border-radius:6px;padding:7px 9px;}
  .row{display:grid;grid-template-columns:1fr 1fr 1fr;gap:12px;}
  .actions{display:flex;gap:8px;margin-top:14px;flex-wrap:wrap;}
  button{border:0;border-radius:6px;padding:8px 14px;font-weight:600;cursor:pointer;background:#4f9cf9;color:#08101d;}
  button.ghost{background:transparent;color:#e6e9ef;border:1px solid #2a2f3a;}
  button.red{background:#f2555a;color:#1a0506;}
  .msg{font-size:12px;color:#8a94a6;margin-left:4px;align-self:center;}
  code{font-family:ui-monospace,Consolas,monospace;font-size:12px;color:#8a94a6;}
</style></head><body><div class="wrap">
  <h1>Workawatcher Agent</h1>
  <div class="sub">v<span id="version">-</span> · <span id="hostname">-</span> · <span id="os">-</span></div>

  <div class="card">
    <h2>Status</h2>
    <div class="grid">
      <div><div class="k">Agent</div><div class="v" id="running">-</div></div>
      <div><div class="k">Sample terkumpul</div><div class="v" id="samples">-</div></div>
      <div><div class="k">Kirim berikutnya</div><div class="v" id="next">-</div></div>
      <div><div class="k">Terakhir kirim</div><div class="v" id="lastSent">-</div></div>
      <div><div class="k">HTTP dashboard</div><div class="v" id="lastHttp">-</div></div>
      <div><div class="k">Error terakhir</div><div class="v" id="lastError">-</div></div>
    </div>
    <div style="margin-top:12px"><div class="k">Agent ID</div><code id="agentId">-</code></div>
  </div>

  <div class="card">
    <h2>Konfigurasi</h2>
    <label for="url">URL dashboard (http://host:port)</label>
    <input id="url" type="text" spellcheck="false">
    <div class="row">
      <div><label for="interval">Interval kirim (menit)</label><input id="interval" type="number" min="5" max="120"></div>
      <div><label for="start">Jam mulai</label><input id="start" type="number" min="0" max="23"></div>
      <div><label for="end">Jam selesai</label><input id="end" type="number" min="0" max="23"></div>
    </div>
    <div class="actions">
      <button id="save">Simpan konfigurasi</button>
      <button class="ghost" id="startBtn">Start agent</button>
      <button class="ghost" id="stopBtn">Stop agent</button>
      <button class="red" id="quit">Keluar</button>
      <span class="msg" id="msg"></span>
    </div>
    <div class="k" style="margin-top:10px">File: <code id="configPath">-</code></div>
  </div>
</div>
<script>
"use strict";
let filled = false;
const $ = (id) => document.getElementById(id);
const time = (ts) => ts ? new Date(ts * 1000).toLocaleString("id-ID") : "-";
async function load() {
  try {
    const s = await fetch("/api/status").then((r) => r.json());
    $("version").textContent = s.version;
    $("hostname").textContent = s.hostname;
    $("os").textContent = s.os || "-";
    $("running").textContent = s.running ? "berjalan" : "berhenti";
    $("running").className = "v " + (s.running ? "ok" : "warn");
    $("samples").textContent = s.samples;
    $("next").textContent = s.running ? (s.next_send_at || "-") : "-";
    $("lastSent").textContent = time(s.last_sent_at);
    $("lastHttp").textContent = s.last_http_status || "-";
    $("lastHttp").className = "v " + (s.last_http_status ? "ok" : "bad");
    $("lastError").textContent = s.last_error || "-";
    $("lastError").className = "v " + (s.last_error ? "bad" : "");
    $("agentId").textContent = s.agent_id;
    $("configPath").textContent = s.config_path;
    if (!filled) {
      $("url").value = s.dashboard_url;
      $("interval").value = s.interval_minutes;
      $("start").value = s.window_start_hour;
      $("end").value = s.window_end_hour;
      filled = true;
    }
  } catch (e) {
    $("lastError").textContent = "tidak bisa menghubungi agent: " + e.message;
  }
}
async function post(path, body) {
  const res = await fetch(path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || ("HTTP " + res.status));
  return data;
}
$("save").onclick = async () => {
  try {
    await post("/api/config", {
      dashboard_url: $("url").value.trim(),
      interval_minutes: Number($("interval").value),
      window_start_hour: Number($("start").value),
      window_end_hour: Number($("end").value)
    });
    $("msg").textContent = "tersimpan";
  } catch (e) { $("msg").textContent = "gagal: " + e.message; }
};
$("startBtn").onclick = async () => { await post("/api/running", { running: true }); $("msg").textContent = "agent dijalankan"; load(); };
$("stopBtn").onclick = async () => { await post("/api/running", { running: false }); $("msg").textContent = "agent dihentikan"; load(); };
$("quit").onclick = async () => {
  if (!confirm("Hentikan agent? Monitoring berhenti sampai aplikasi dijalankan lagi.")) return;
  await fetch("/api/quit", { method: "POST" }).catch(() => {});
  document.body.innerHTML = "<p style='font-family:system-ui;padding:20px'>Agent berhenti. Jendela ini boleh ditutup.</p>";
};
load();
setInterval(load, 5000);
</script></body></html>
"##;
