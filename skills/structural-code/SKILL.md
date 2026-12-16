---
id: structural-code
version: "1.0"
requires_cli: ["sg"]
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["outline_file", "ast_grep_exec"]
triggers:
  keywords: ["ast", "refactor", "simbol", "struct", "fungsi", "rename", "pola", "outline", "arsitektur"]
  signals: ["multi_file_refactor"]
---

## WHEN
Gunakan untuk memetakan struktur simbol file (`outline_file`), mencari pola kode berbasis AST tanpa false-positive komentar/string, atau melakukan refactor struktural lintas file.

## COMMANDS
1. Pemetaan simbol cepat: panggil `outline_file` sebelum membaca rentang baris.
2. Cari pola AST: `sg -p "<pattern>" -l <lang> <path>` (batasi hasil max 40 baris).
3. Refactor AST (wajib Approval Card): `sg -p "<pattern>" -r "<rewrite>" -l <lang> <path> --update-all`.

## ANTI-PATTERNS
- DILARANG memakai regex mentah untuk refactor sintaks kompleks jika `sg` tersedia.
- DILARANG membaca seluruh file besar tanpa `outline_file` lebih dulu.
- DILARANG mencetak lebih dari 40 baris match AST sekaligus ke context.

## OUTPUT CONTRACT
Sebutkan file, rentang baris, serta ringkasan simbol atau perubahan AST yang diterapkan secara presisi.
