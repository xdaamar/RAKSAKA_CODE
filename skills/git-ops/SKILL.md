---
id: git-ops
version: "1.0"
requires_cli: ["git"]
tier1_builtin: false
requires_vision: false
ram_tier: low
exclusive_tools: ["git_exec"]
triggers:
  keywords: ["git", "commit", "diff", "branch", "status", "merge", "stash", "rollback", "pr", "gh", "riwayat"]
  signals: ["git_operation_request"]
---

## WHEN
Gunakan untuk memeriksa status repository, meninjau `git diff` perubahan kode, membuat branch/commit terstruktur, atau melakukan rollback aman bersinergi dengan Undo Last Turn.

## COMMANDS
1. Cek status & ringkasan: `git status -sb` dan `git diff --stat`.
2. Tinjau diff terfokus: `git diff -U3 <file>` (batasi max 60 baris output).
3. Commit rapi (wajib Approval Card jika mutasi): `git add <files> && git commit -m "<type>: <ringkasan>"`.

## ANTI-PATTERNS
- DILARANG menjalankan `git push --force`, `git reset --hard`, atau `git clean -fd` tanpa persetujuan eksplisit Tuan Damar via Approval Card.
- DILARANG memakai `git add -A` jika ada file `.tmp`, secret `.env`, atau artefak build yang belum dicek di `git status`.
- DILARANG mencetak diff ribuan baris sekaligus ke context.

## OUTPUT CONTRACT
Ringkas status branch, daftar file berubah, serta hash commit atau aksi git yang berhasil dijalankan.
