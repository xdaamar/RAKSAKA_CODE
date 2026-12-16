---
id: spec-verify
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["shell_exec"]
triggers:
  keywords: ["buat", "implementasi", "fitur", "rencana", "spec", "verifikasi", "build", "test", "modul", "script"]
  signals: ["multi_step_implementation"]
---

## WHEN
Gunakan sebelum memulai implementasi fitur baru, pembuatan script/modul multi-langkah, atau perubahan kode yang wajib dibuktikan dengan hasil build/test nyata.

## COMMANDS
1. Susun Micro-Spec (maksimal 3-5 langkah atomik bernomor, target file jelas).
2. Eksekusi langkah satu per satu menggunakan `read_range` -> `apply_patch`.
3. Wajib jalankan verifikasi akhir sesuai bahasa (`cargo check` / `cargo test` / `python -m py_compile` / `npm test`).

## ANTI-PATTERNS
- DILARANG melakukan *vibe-coding* menulis ulang seluruh file tanpa rencana 3-5 langkah.
- DILARANG mengklaim "sudah selesai / berfungsi" sebelum command verifikasi benar-benar dijalankan dan sukses.
- DILARANG membuat rencana panjang > 5 poin yang memboroskan token `<think>`.

## OUTPUT CONTRACT
Tampilkan checklist singkat 3-5 langkah yang dieksekusi beserta ringkasan bukti output command verifikasi terakhir.
