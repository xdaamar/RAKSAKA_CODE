---
id: playwright-browser
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: medium_chromium
exclusive_tools: ["browser_exec", "http_inspect"]
triggers:
  keywords: ["playwright", "e2e", "browser", "console", "dom", "form", "klik", "selector", "render", "spa"]
  signals: ["browser_e2e_request"]
cleanup_on_pause: "agent-browser close"
---

## WHEN
Gunakan untuk pengujian E2E browser, inspeksi DOM yang dirender JavaScript, menangkap error console browser, atau otomasi form via `playwright` / `npx playwright` / `agent-browser` (dengan fallback `http_inspect` untuk halaman statis).

## COMMANDS
1. Cek ketersediaan `playwright` / `npx playwright` atau `agent-browser`; untuk halaman statis gunakan `http_inspect` dulu agar hemat RAM.
2. Untuk interaksi JS/E2E: jalankan skenario headless dengan batas waktu singkat, tangkap error console & status HTTP penting.
3. Tutup sesi browser setelah selesai agar memori Chromium bebas kembali.

## ANTI-PATTERNS
- DILARANG dump seluruh HTML mentah atau trace raksasa ke context.
- DILARANG menyalakan browser headless jika endpoint cukup diperiksa lewat `http_inspect`.
- DILARANG membiarkan daemon browser berjalan menggantung setelah tugas selesai.

## OUTPUT CONTRACT
Ringkas status navigasi, error console/network penting, dan hasil assertion E2E maksimal 15 baris.
