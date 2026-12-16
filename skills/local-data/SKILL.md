---
id: local-data
version: "1.0"
requires_cli: ["duckdb"]
tier1_builtin: false
requires_vision: false
ram_tier: low
exclusive_tools: ["data_query"]
triggers:
  keywords: ["csv", "json", "parquet", "sqlite", "sql", "duckdb", "log", "data", "tabel", "aggregasi", "query"]
  signals: ["has_data_file"]
---

## WHEN
Gunakan untuk menganalisis, memfilter, atau mengaggregasi file data berukuran besar (CSV, JSON/NDJSON, Parquet, SQLite, atau log terstruktur) tanpa memuat isi file ke context LLM.

## COMMANDS
1. Cek skema cepat (read-only): `duckdb -json -c "DESCRIBE SELECT * FROM read_auto('<file>');"`
2. Query aggregasi padat (batasi `LIMIT 25`): `duckdb -json -c "SELECT ... FROM '<file>' WHERE ... LIMIT 25;"`
3. Untuk database SQLite: `sqlite3 -readonly -json <db> "<SELECT query LIMIT 25>"`

## ANTI-PATTERNS
- DILARANG membaca file CSV/JSON/log besar memakai `read_range` berulang-ulang.
- DILARANG menjalankan query `DELETE`, `DROP`, `UPDATE`, atau `COPY TO` tanpa konfirmasi Approval Card.
- DILARANG mengembalikan hasil query tanpa `LIMIT` (maksimal 25 baris ke context).

## OUTPUT CONTRACT
Tampilkan query SQL yang dijalankan dan ringkasan hasil tabel/JSON padat (maksimal 25 baris).
