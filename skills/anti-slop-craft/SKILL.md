---
id: anti-slop-craft
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: false
ram_tier: low
exclusive_tools: ["read_range", "apply_patch"]
triggers:
  keywords: ["anti-slop", "clean-code", "kualitas", "review", "boilerplate", "rapikan", "craft", "minimal", "refactor", "slop"]
  signals: ["code_quality_review"]
---

## WHEN
Gunakan saat menulis, mereview, atau merapikan kode agar bebas AI-slop: menghilangkan boilerplate generik, placeholder TODO malas, import halusinasi, abstraksi berlebihan, dan fungsi yang terlalu gemuk.

## COMMANDS
1. Baca kode target lewat `read_range` dan identifikasi kode mati, placeholder, atau abstraksi tak perlu.
2. Terapkan perubahan bedah minimal lewat `apply_patch` (jaga gaya konvensi repo yang ada).
3. Verifikasi hasil dengan build/test nyata sebelum menyatakan kode bersih.

## ANTI-PATTERNS
- DILARANG meninggalkan `todo!()`, `unimplemented!()`, `// ... rest of code`, atau stub kosong tanpa diminta.
- DILARANG mengarang import, API, atau dependency yang tidak ada di manifest proyek.
- DILARANG menambahkan komentar basi yang hanya mengulang nama variabel/baris kode.

## OUTPUT CONTRACT
Ringkas pembersihan yang dilakukan dalam poin padat: item slop yang dihapus, alasan teknis, dan bukti build/test hijau.
