---
id: visual-inspector
version: "1.0"
requires_cli: []
tier1_builtin: true
requires_vision: true
ram_tier: low
exclusive_tools: ["inspect_attached_image"]
triggers:
  keywords: ["gambar", "screenshot", "foto", "ui", "layout", "tampilan", "diagram", "mockup", "visual", "png", "jpg"]
  signals: ["has_image_attachment"]
---

## WHEN
Gunakan hanya ketika Tuan Damar melampirkan gambar/screenshot UI, error dialog, mockup desain, atau diagram arsitektur dan model aktif memiliki capability vision.

## COMMANDS
1. Pastikan probe `/api/show` menyatakan model mendukung vision (bila tidak, Raksaka otomatis menolak & menulis `[WARN][VISION]`).
2. Analisis elemen visual yang dilampirkan (teks error, layout, warna, jarak, komponen UI, atau alur diagram).
3. Petakan temuan visual ke file kode sumber relevan via `search_code` / `read_range`.

## ANTI-PATTERNS
- DILARANG mengarang isi gambar jika tidak ada lampiran gambar atau model berstatus non-vision.
- DILARANG menyalin ulang seluruh teks panjang dari screenshot jika cukup diringkas poin intinya.

## OUTPUT CONTRACT
Ringkas elemen visual kunci yang terlihat, identifikasi masalah/kebutuhan, lalu berikan langkah atau patch kode konkret.
