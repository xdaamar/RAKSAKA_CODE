---
id: perf-profiler
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["perf_check"]
triggers:
  keywords: ["perf", "performa", "lambat", "cpu", "ram", "memori", "bocor", "leak", "latency", "benchmark", "profil"]
  signals: ["performance_analysis_request"]
---

## WHEN
Gunakan untuk memantau bottleneck RAM/CPU/ukuran binary, mendeteksi pola alokasi berlebih/loop panas di kode sumber, atau memverifikasi anggaran memori `<= 15 MB` Raksaka.

## COMMANDS
1. Panggil `perf_check` pada workspace atau modul target untuk memeriksa snapshot RAM/CPU & pola hotspot kode.
2. Untuk bottleneck kode spesifik, baca rentang baris terkait lewat `read_range`.
3. Usulkan optimasi minimal berdasar data nyata (hindari alokasi heap berulang di hot path).

## ANTI-PATTERNS
- DILARANG melakukan micro-optimization tanpa bukti bottleneck nyata.
- DILARANG mengubah struktur besar hanya demi spekulasi kecepatan.
- DILARANG mengabaikan batas RAM `<= 15 MB` pada aplikasi desktop lokal.

## OUTPUT CONTRACT
Sajikan ringkasan metrik terukur (RAM/binary/hotspot), akar bottleneck utama, dan saran optimasi konkret (maksimal 12 baris).
