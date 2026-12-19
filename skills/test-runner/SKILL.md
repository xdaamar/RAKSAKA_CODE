---
id: test-runner
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["test_runner"]
triggers:
  keywords: ["test", "pytest", "cargo test", "jest", "vitest", "unittest", "go test", "verifikasi", "regresi", "coverage"]
  signals: ["test_execution_request"]
---

## WHEN
Gunakan untuk menjalankan suite unit/integration test terfokus di proyek Rust, Python, JavaScript/TypeScript, atau Go dan merangkum hasil pass/fail secara ringkas dan akurat.

## COMMANDS
1. Panggil `test_runner` dengan target filter spesifik jika memungkinkan (mis. nama crate/file/test).
2. Jika test gagal, baca file & baris assertion gagal lewat `read_range`.
3. Perbaiki akar masalah secara minimal lewat `apply_patch` lalu jalankan ulang `test_runner`.

## ANTI-PATTERNS
- DILARANG mengklaim test lulus tanpa output nyata dari `test_runner`.
- DILARANG menghapus/skip test atau memakai `#[ignore]` hanya agar hijau.
- DILARANG mencetak ribuan baris log test sukses ke context.

## OUTPUT CONTRACT
Laporkan: (1) Perintah & Target, (2) Ringkasan Pass/Fail/Skipped, (3) Detail singkat test yang gagal (bila ada).
