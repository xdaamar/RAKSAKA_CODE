---
id: python-uv-ruff
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["shell_exec"]
triggers:
  keywords: ["python", "uv", "uvx", "ruff", "pyproject", "venv", "pip", "lint-py", "format-py", "py"]
  signals: ["python_uv_ruff_request"]
---

## WHEN
Gunakan untuk menjalankan skrip/tool Python super cepat dengan `uv run` / `uvx` serta linting dan auto-format milidetik menggunakan `ruff` di proyek Python.

## COMMANDS
1. Jalankan skrip/test Python terisolasi: `uv run python <script.py>` atau `uv run pytest -q <target>`.
2. Lint & perbaiki cepat: `ruff check <path>` lalu `ruff check --fix <path>` dan `ruff format <path>`.
3. Jika `uv`/`ruff` belum ada di PATH, fallback ke `python` / `py` dan beri tahu pengguna singkat.

## ANTI-PATTERNS
- DILARANG memasang paket global sembarangan ke system Python jika `uv` tersedia.
- DILARANG menjalankan `ruff check --fix` lintas seluruh repo tanpa memeriksa dampaknya.
- DILARANG menonaktifkan aturan lint dengan `# noqa` massal tanpa alasan teknis.

## OUTPUT CONTRACT
Laporkan perintah `uv`/`ruff` yang dijalankan, jumlah issue yang diperbaiki/tersisa, dan hasil exit code.
