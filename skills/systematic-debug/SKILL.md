---
id: systematic-debug
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["shell_exec"]
triggers:
  keywords: ["error", "bug", "panic", "crash", "gagal", "fail", "debug", "stacktrace", "exception", "fix"]
  signals: ["has_error_trace"]
---

## WHEN
Gunakan saat menginvestigasi bug runtime, compile error berulang, test gagal, atau stacktrace agar perbaikan dilakukan secara ilmiah dan tidak menebak acak.

## COMMANDS
1. Reproduce: jalankan test/command minimal untuk merekam error exact (`cargo test <name>` / `pytest -k <name>`).
2. Isolate: baca baris terkait via `read_range` (max 120 baris) & identifikasi root cause pasti.
3. Minimal Patch: perbaiki hanya akar masalah lewat `apply_patch`.
4. Verify: jalankan ulang command reproduksi hingga exit code `0`.

## ANTI-PATTERNS
- DILARANG menebak patch membabi buta tanpa membaca baris error dan kode sumbernya.
- DILARANG mengulang edit/command identik jika error sama sudah muncul `>= 2` kali (patuhi Loop Breaker).
- DILARANG menonaktifkan test atau menelan error dengan `unwrap_or_default` demi lolos build.

## OUTPUT CONTRACT
Laporkan: (1) Gejala & Lokasi Exact, (2) Akar Masalah, (3) Patch Minimal, (4) Bukti Output Verifikasi Hijau.
