---
id: github-ops
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["shell_exec"]
triggers:
  keywords: ["github", "gh", "pr", "pull-request", "issue", "actions", "workflow", "ci", "release", "run"]
  signals: ["github_ops_request"]
---

## WHEN
Gunakan untuk operasi platform GitHub via `gh` CLI: membuat/meninjau Pull Request, triase issue, memeriksa log GitHub Actions CI/CD, atau status rilis (terpisah dari operasi `git` lokal).

## COMMANDS
1. Cek PR/Issue: `gh pr list --limit 10` / `gh issue list --limit 10` / `gh pr view <id>`.
2. Cek CI/CD: `gh run list --limit 5` dan `gh run view <id> --log-failed` (ringkas baris error saja).
3. Aksi mutasi (`gh pr create`, `gh release create`, `gh issue close`) wajib mengikuti Approval Card pengguna.

## ANTI-PATTERNS
- DILARANG mencetak log CI penuh ribuan baris ke context.
- DILARANG membuat/menutup PR atau rilis tanpa konfirmasi pengguna.
- DILARANG mengekspos token autentikasi GitHub ke output chat atau file proyek.

## OUTPUT CONTRACT
Ringkas status PR/issue/run CI beserta link atau baris kegagalan utama maksimal 12 baris.
