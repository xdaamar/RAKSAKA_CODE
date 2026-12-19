---
id: code-intelligence
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["memory_graph", "search_code"]
triggers:
  keywords: ["call-graph", "impact", "ripple", "caller", "callee", "pemanggil", "dampak", "trace", "cross-file", "lintas-file"]
  signals: ["code_impact_analysis"]
---

## WHEN
Gunakan untuk melacak call-graph lintas file, analisis dampak (impact analysis), dan pemetaan ripple dependensi sebelum refactor besar (berbeda dari `structural-code` yang fokus pada AST satu pola).

## COMMANDS
1. Panggil `memory_graph` dengan nama simbol/modul target untuk memetakan import dan relasi lintas file.
2. Lengkapi lokasi definisi dan pemanggil kritis dengan `search_code` terfokus.
3. Susun daftar file terdampak dan urutan perubahan aman sebelum memanggil `apply_patch`.

## ANTI-PATTERNS
- DILARANG mengubah signature fungsi publik tanpa mengecek seluruh caller lintas crate/modul.
- DILARANG membaca semua file di repo satu per satu ketika `memory_graph` sudah memetakan relasi.
- DILARANG menebak bahwa sebuah fungsi tidak dipakai tanpa bukti pencarian.

## OUTPUT CONTRACT
Tampilkan peta singkat: (1) Simbol Target, (2) Daftar Caller/File Terdampak, (3) Risiko & Urutan Refactor Aman.
