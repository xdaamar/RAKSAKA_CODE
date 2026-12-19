---
id: dependency-audit
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["dependency_audit"]
triggers:
  keywords: ["dependency", "dependensi", "cve", "lockfile", "cargo.toml", "package.json", "requirements.txt", "supply-chain", "audit", "versi"]
  signals: ["dependency_audit_request"]
---

## WHEN
Gunakan saat memeriksa kesehatan dependensi proyek (Rust `Cargo.toml`/`Cargo.lock`, Node `package.json`, Python `requirements.txt`/`pyproject.toml`), risiko versi `*`/wildcard, URL git/http tidak aman, atau audit supply-chain.

## COMMANDS
1. Panggil `dependency_audit` pada root workspace (atau sub-folder proyek).
2. Jika ada temuan versi wildcard, source `http://`, atau crate/package rentan, baca manifest terkait lewat `read_range`.
3. Rekomendasikan pin versi stabil atau patch minimal lewat `apply_patch` bila diminta.

## ANTI-PATTERNS
- DILARANG menjalankan `cargo update` / `npm upgrade` massal tanpa izin.
- DILARANG menebak nomor CVE tanpa bukti dari scanner atau manifest lokal.
- DILARANG menonaktifkan lockfile atau verifikasi checksum.

## OUTPUT CONTRACT
Ringkas temuan per ekosistem: `[Severity] Manifest:Baris — Package/Masalah & Saran Perbaikan` (maksimal 15 baris).
