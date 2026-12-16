---
id: live-docs
version: "1.0"
requires_cli: ["ctx7"]
tier1_builtin: false
requires_vision: false
ram_tier: low
exclusive_tools: ["docs_lookup"]
triggers:
  keywords: ["docs", "dokumentasi", "api", "versi", "crate", "library", "sdk", "ctx7", "context7", "syntax"]
  signals: ["external_library_question"]
---

## WHEN
Gunakan saat membutuhkan dokumentasi resmi, signature fungsi, atau contoh penggunaan API versi terbaru dari library/crate/package eksternal agar tidak berhalusinasi.

## COMMANDS
1. Cari library ID: `ctx7 search "<nama_library>"`
2. Ambil dokumentasi topik spesifik: `ctx7 docs <library_id> "<topik_singkat>" --tokens 1200`
3. Hasil otomatis di-cache di SQLite `docs_cache` selama 24 jam.

## ANTI-PATTERNS
- DILARANG menebak signature API library pihak ketiga dari ingatan jika versi berubah.
- DILARANG mengambil dokumentasi > 2000 token sekaligus yang memenuhi context 8K.
- DILARANG menyalakan browser Chromium hanya untuk membaca docs teks.

## OUTPUT CONTRACT
Sertakan hanya signature API relevan, versi library, dan contoh kode minimal yang langsung bisa dipakai.
