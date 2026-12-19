---
id: memory-graph
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["memory_graph"]
triggers:
  keywords: ["relasi", "memori", "graph", "pelajaran", "lesson", "riwayat", "recall", "arsitektur", "pola", "history"]
  signals: ["memory_recall_request"]
---

## WHEN
Gunakan saat menelusuri pelajaran episodik lintas sesi, koreksi skill sebelumnya, atau peta keterkaitan antar konsep/modul yang sudah pernah disimpan Raksaka di SQLite lokal.

## COMMANDS
1. Panggil `memory_graph` dengan kata kunci singkat (mis. `query: "build_error"` atau `"win32"`).
2. Tinjau top pelajaran relevan & statistik keberhasilan skill yang kembali.
3. Terapkan pola perbaikan yang sudah terbukti sebelum mencoba pendekatan baru.

## ANTI-PATTERNS
- DILARANG memuat seluruh tabel `episodic_lessons` ke context 8K.
- DILARANG menyimpan rahasia/token/password ke dalam catatan memori.
- DILARANG mengabaikan koreksi skill yang pernah terbukti berhasil.

## OUTPUT CONTRACT
Sajikan maksimal 5 poin pelajaran/relasi paling relevan beserta implikasinya untuk tugas saat ini.
