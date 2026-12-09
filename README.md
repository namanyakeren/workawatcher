# Workawatcher — dashboard 0.1.1, agent 0.1.0

Agent pemantau anomali untuk mesin POS Windows + dashboard penerima laporan.
Agent mengumpulkan metrik resource, proses, disk, antrian printer, dan event log,
lalu mengirim ringkasan + rekomendasi ke dashboard setiap 30 menit pada jam
09:00–22:00 (jam mesin agent).

```
agent (Rust, Windows)  --HTTP POST /api/report-->  dashboard (TypeScript/Node)  -->  SQLite 14 hari
```

## Struktur

```
agent/       agent Rust: tray icon, UI lokal, sampling, analisis, pengiriman
dashboard/   dashboard Node (tanpa dependency eksternal) + UI web
install.ps1  installer agent (ada di agent/)
docker-compose.yml
```

## Dashboard

Butuh Node.js >= 24 (memakai `node:sqlite` dan TypeScript bawaan).

```bash
cd dashboard
PORT=8787 DB_PATH=./data/watcher.db node src/server.ts
# buka http://localhost:8787
```

Docker / Podman:

```bash
docker compose up -d --build
# port host bisa diganti: PORT=9000 docker compose up -d
```

Data SQLite disimpan di volume `watcher-data` (`/data/watcher.db`) dan
otomatis dipangkas ke 14 hari setiap ada laporan masuk.

Agent baru langsung diterima dan tampil memakai nama hostname. Ganti nama
site lewat field nama di dashboard.

Endpoint:

| Method | Path | Keterangan |
|---|---|---|
| POST | `/api/report` | dipakai agent, header `x-agent-id` |
| GET | `/api/agents` | daftar agent + status online |
| GET | `/api/agents/:id/reports?limit=48` | riwayat laporan |
| PATCH | `/api/agents/:id` | ubah nama site `{ "name": "..." }` |
| GET | `/api/health` | versi dashboard |

> Dashboard tidak memakai autentikasi (sesuai PRD: tanpa konfigurasi ribet).
> Pasang di jaringan internal atau di belakang reverse proxy yang punya login.

## Agent

Build di Windows:

```powershell
cd agent
cargo build --release
# hasil: target\release\workawatcher-agent.exe
```

Install ke `D:\KS\watcher` + autostart + jalankan:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1 -DashboardUrl http://IP-DASHBOARD:8787
```

Agent berjalan di tray. Double-click ikon membuka UI kecil di browser
(`http://127.0.0.1:47810`) untuk melihat status, mengubah konfigurasi,
start/stop, dan keluar. Semua analisa berjalan di background.

Isi `config.json` (bisa diubah dari UI kapan saja):

```json
{
  "dashboard_url": "http://192.168.1.10:8787",
  "interval_minutes": 30,
  "window_start_hour": 9,
  "window_end_hour": 22,
  "running": true
}
```

File `config.json`, `agent-id.txt` (identitas agent), dan ID tersimpan di
folder exe. Hanya `dashboard_url` yang wajib diisi saat instalasi; sisanya
default sesuai PRD.

### Yang dianalisa setiap jendela

- CPU sistem (rata-rata, puncak) dan per proses (rata-rata, puncak, jam puncak, RAM puncak) — 15 proses teratas.
- RAM terpakai/puncak dan total.
- Ruang disk per mount.
- Status service Print Spooler, jumlah job, job macet > 5 menit.
- Error/warning Event Log sistem 30 menit terakhir beserta sumber teratas.
- Deteksi: CPU/RAM tinggi, lonjakan mendadak per proses, disk menipis, printer macet, error sistem berulang, antivirus yang memakai CPU.
- Ringkasan + rekomendasi tindakan (Bahasa Indonesia) dikirim bersama laporan.

Analisa bersifat heuristik: menunjuk tersangka dan langkah pemeriksaan,
bukan diagnosis pasti. Laporan yang gagal terkirim tidak dibuang; data
diakumulasi dan dikirim pada slot berikutnya.

### Windows 7

Rust resmi menghentikan target Windows 7 pada toolchain biasa. Untuk mesin
Windows 7, build dengan target tier-3 `x86_64-win7-windows-msvc`
(nightly + `-Z build-std`); mesin Windows 10/11 memakai build biasa.
Belum diuji di Windows 7/10/11 dari lingkungan ini (tidak ada mesin Windows),
hanya dikompilasi untuk target `x86_64-pc-windows-gnu`.

Batasan versi 0.1.0: agent hanya memakai HTTP (bukan HTTPS), belum membaca
alur/network flow, dan belum ada retry di luar slot 30 menit. Tray menu hanya
double-click (tidak ada menu klik kanan); keluar lewat tombol di UI.

## Versi

- Agent dan dashboard punya versi sendiri (`Cargo.toml`, `package.json`).
- Rilis pertama `0.1.0`; perubahan berikutnya naik versi dan langsung di-commit.
