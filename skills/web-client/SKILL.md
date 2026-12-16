---
id: web-client
version: "1.0"
requires_cli: ["agent-browser"]
tier1_builtin: true
requires_vision: false
ram_tier: medium_chromium
exclusive_tools: ["http_inspect", "browser_exec"]
triggers:
  keywords: ["http://", "https://", "localhost", "web", "browser", "header", "api", "scrape", "klik", "halaman"]
  signals: ["has_url_in_prompt"]
cleanup_on_pause: "agent-browser close"
---

## WHEN
Gunakan untuk inspeksi endpoint HTTP/API, audit security header (CSP/HSTS/CORS), membaca halaman web statis, atau menguji/berinteraksi dengan halaman web berbasis JavaScript/SPA.

## COMMANDS
1. Tier-1 (WAJIB COBA DULU, <5 MB RAM): panggil `http_inspect` untuk GET/HEAD, cek status code, response header, JSON API, atau teks halaman statis.
2. Tier-2 (HANYA JIKA BUTUH JS/SPA/KLIK): panggil `browser_exec` dengan urutan:
   - `agent-browser --idle-timeout 2m open <URL>`
   - `agent-browser snapshot -i` (ambil elemen interaktif `@e1`, `@e2`)
   - `agent-browser click @e1` atau `agent-browser fill @e2 "teks"`
   - `agent-browser close` (WAJIB tutup setelah selesai agar RAM Chromium bebas!)

## ANTI-PATTERNS
- DILARANG dump HTML mentah seluruh halaman ke context.
- DILARANG menyalakan `agent-browser` kalau cukup pakai `http_inspect` (Tier-1).
- DILARANG menebak CSS selector panjang bila `@e1` tersedia di `snapshot -i`.

## OUTPUT CONTRACT
Ringkas temuan HTTP/DOM dalam poin padat maksimal 15 baris dan pastikan sesi `agent-browser` sudah ditutup bila Tier-2 sempat dibuka.
