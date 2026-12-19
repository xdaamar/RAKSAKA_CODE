---
id: cli-anything
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["shell_exec"]
triggers:
  keywords: ["cli-anything", "harness", "wrapper", "gui", "headless", "automation", "json-cli", "libreoffice", "blender", "gimp"]
  signals: ["cli_harness_request"]
---

## WHEN
Gunakan saat membangun atau memanggil wrapper CLI agent-native (`cli-anything-*`) beroutput `--json` untuk mengoperasikan software GUI atau tool desktop secara deterministik tanpa klik piksel rapuh.

## COMMANDS
1. Cek apakah binary `cli-anything-<app>` tersedia di PATH; jika ada, panggil dengan flag `--json` / subcommand terstruktur.
2. Saat merancang harness baru: petakan aksi inti ke subcommand CLI dengan stdout JSON valid dan exit code tegas.
3. Validasi output JSON sebelum melanjutkan ke langkah berikutnya.

## ANTI-PATTERNS
- DILARANG memakai otomasi klik koordinat layar jika wrapper CLI/headless tersedia.
- DILARANG mengabaikan exit code non-zero atau stderr dari subprocess.
- DILARANG menulis output biner mentah ke context LLM.

## OUTPUT CONTRACT
Sebutkan command/subcommand yang dijalankan, ringkasan JSON hasil utama, dan status verifikasi harness.
