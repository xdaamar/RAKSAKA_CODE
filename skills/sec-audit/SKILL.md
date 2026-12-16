---
id: sec-audit
version: "1.0"
requires_cli: ["semgrep"]
tier1_builtin: false
requires_vision: false
ram_tier: low
exclusive_tools: ["semgrep_scan"]
triggers:
  keywords: ["security", "audit", "sast", "owasp", "cwe", "kerentanan", "vuln", "xss", "sqli", "taint", "semgrep"]
  signals: ["security_review_request"]
---

## WHEN
Gunakan untuk audit keamanan source code defensif (SAST), taint tracing source-to-sink, review konfigurasi/IaC, threat modeling, dan penyusunan patch remediasi aman.

## COMMANDS
1. Scan cepat aturan default: `semgrep --config auto --json --quiet <target>` (ringkas ke max 15 temuan teratas).
2. Scan ruleset spesifik: `semgrep --config p/owasp-top-ten --config p/rust <target>`.
3. Verifikasi patch: jalankan ulang `semgrep` pada file yang sudah diperbaiki.

## ANTI-PATTERNS
- DILARANG keras membuat payload eksploitasi ofensif, malware, atau serangan aktif.
- DILARANG melaporkan kerentanan tebakan tanpa bukti baris kode atau temuan `semgrep`.
- DILARANG mengabaikan validasi input/sanitasi saat menyusun patch remediasi.

## OUTPUT CONTRACT
Sajikan temuan dalam format: `[Severity | CWE] File:Baris — Akar Masalah & Patch Remediasi Defensif` (maksimal 15 baris).
