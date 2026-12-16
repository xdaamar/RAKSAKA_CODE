# Raksaka Code — Architecture & PRD Foundation Blueprint (v0.4 — Ergonomic Plaintext UI & Baked Persona Brain)

> **Product Form:** Native Windows Desktop GUI Application (`.exe`, Zero-CMD, Double-Click Launch)  
> **Strict Client Memory Budget:** **`<= 15 MB` Private Working Set** (untuk aplikasi Raksaka GUI itu sendiri)  
> **Primary Hardware Baseline:** Advan Workplus — Windows 11 Home (26H2), AMD Ryzen 5 6600H (6C/12T @ 3.30 GHz, TjMax ~95–100°C), 16.0 GB LPDDR5-6400 (`13.7 GB` usable + `2.0 GB` UMA Radeon 660M), SSD 477 GB (`~78 GB` free)  
> **Primary Target Model:** `huihui_ai/qwen3.5-abliterated:9b` (Text + Vision, via Ollama -> dikalibrasi menjadi `raksaka-qwen3.5:9b`)

---

## 1. Keputusan Arsitektur Kunci: Native GUI `<= 15 MB` RAM (Tanpa CMD, Tanpa Browser Engine)

Agar aplikasi bisa langsung dibuka sebagai **GUI Desktop Windows** (tanpa perlu buka CMD/terminal) namun tetap ketat di bawah **`15 MB` RAM**:

### 1.1 Pemilihan UI Stack (Mengapa Bukan Electron / Tauri / WGPU?)

| Pendekatan UI | Estimasi RAM Idle Windows 11 | Kelayakan Target `<= 15 MB` |
| :--- | :--- | :--- |
| Electron / Node | `150 – 300+ MB` | ❌ Tidak layak |
| Tauri (WebView2 / Edge) | `60 – 140 MB` | ❌ Tidak layak (WebView2 sendiri sudah puluhan MB) |
| `eframe` / `iced` (WGPU/DX12) | `35 – 85 MB` | ⚠️ Berisiko tinggi (shader, swapchain framebuffer, font atlas GPU) |
| **Pure Win32 Native (`windows-rs` + GDI/Direct2D ringan) atau `fltk-rs` (static)** | **`4 – 12 MB`** | ✅ **Paling realistis & konsisten di bawah 15 MB** |

**Rekomendasi Stack UI Utama:**
- **Pure Rust + Native Win32 (`windows` crate)** dengan custom dark-mode owner-drawn controls (atau GDI double-buffered canvas + DirectWrite hanya jika dibutuhkan), **tanpa embedded browser dan tanpa GPU 3D swapchain**.
- **Aturan Ketat Memori UI (`15 MB Cap`):**
  1. **Virtualized Chat History:** GUI hanya menahan maksimal `~30–40` bubble chat terbaru di RAM. Riwayat lebih lama langsung di-offload ke SQLite dan di-load ulang *on-scroll*.
  2. **Zero Raw Image Retention:** Gambar yang di-import pengguna **tidak pernah** disimpan sebagai bitmap full-resolution di RAM GUI. GUI hanya menyimpan thumbnail kecil (`<= 256px`, ~250 KB), sementara payload base64 untuk model dibuat *on-demand* saat request dan langsung di-`drop()` setelah dikirim ke Ollama.
  3. **Bounded Ring-Buffer untuk Logs & Telemetry:** Grafik CPU/RAM/Suhu menggunakan ring-buffer ukuran tetap (mis. 180 titik data untuk 6 menit @ 2 detik) + log view maksimal 500 baris di memori (sisanya di-flush ke file log rotasi).
  4. **Process-Isolated Engine? Tidak Perlu:** Karena Rust binary native sangat kecil, engine (`core`, `llm`, `guard`, `memory`, `tools`) berjalan dalam **1 proses tunggal (`raksaka.exe`)** dengan background async runtime `tokio` (konfigurasi `current_thread` atau `worker_threads(2)` agar stack thread minimal, hemat ~4–6 MB dibanding default 12 worker threads di Ryzen 6C/12T!).

---

## 2. Arsitektur Workspace Rust (Modular Engine + Ultra-Light GUI)

Meski tampil sebagai GUI, **seluruh logika engine terpisah total dari layer tampilan** agar kuat, deterministik, dan mudah diuji:

```text
raksaka_code/
├── Cargo.toml                  # LTO = "thin"/"fat", strip = true, opt-level = "z"/"s"
├── crates/
│   ├── raksaka-app/            # Entrypoint Win32 GUI (#![windows_subsystem = "windows"])
│   │   ├── formatter/          # Real-time Think-Hider & Markdown-to-Clean-Plaintext Stream Parser
│   │   ├── tabs/               # Tab 1: Agent Workspace | Tab 2: Monitor & Logs | Tab 3: Rules & Skills
│   │   └── widgets/            # 1-Click Calibrate, Pause/Break, Thinking Pill, Plaintext/Code View
│   ├── raksaka-core/           # Agent State Machine, Skill Audit Verifier, Checkpoint, Context Budgeter
│   ├── raksaka-skills/         # 1-Click Ollama Baker (/api/create), Dynamic Skill Router, Tool Pruner
│   ├── raksaka-llm/            # Ollama client, Vision capability detector, KV-prefix, JSON repair
│   ├── raksaka-guard/          # Hardware monitor (RAM, Swap, Thermal Hysteresis, Chromium Orphan Killer)
│   ├── raksaka-memory/         # Built-in rules, SQLite + FTS5 episodic learning & skill self-healing
│   └── raksaka-tools/          # Atomic file patcher, Undo snapshot, Tree-sitter outline, PowerShell gate
├── rules/
│   └── builtin_core.md         # Micro-Constitution rules (di-bake via 1-Click Calibration)
└── skills/                     # 9 Default MECE Micro-SKILL.md (masing-masing <= 450 token, Hard Cap 1–2 aktif/turn)
    ├── web-client/SKILL.md     # Tier-1 Rust HTTP/xh -> Tier-2 agent-browser (JS/SPA)
    ├── structural-code/SKILL.md
    ├── sec-audit/SKILL.md      # Defensive SAST (Semgrep) & OWASP Code Review + Remediation
    ├── live-docs/SKILL.md
    ├── systematic-debug/SKILL.md
    ├── spec-verify/SKILL.md
    ├── visual-inspector/SKILL.md
    ├── local-data/SKILL.md
    └── git-ops/SKILL.md
```

---

## 3. Desain UI Nyaman Dipakai, Hideable Thinking & Auto Markdown-to-Plaintext (`<= 15 MB` RAM)

Agar aplikasi nyaman dipakai berjam-jam tanpa rasa lelah mata maupun sampah simbol Markdown mentah (`**`, `###`, ```` ``` ````), `raksaka-app` menerapkan ergonomi visual native Win32:

### 3.1 Ergonomi Visual & Tipografi (Zero-Bloat Dark Slate)
- **Palet Warna Ramah Mata:** Background utama `#121417` (matte dark slate, tidak silau seperti hitam pekat `#000000`), Card bubble `#1A1D22`, Border halus `#2A2F37`, Teks utama `#E6EAF0`, Teks sekunder `#8B949E`.
- **Tipografi Native Windows:** Teks penjelasan memakai `Segoe UI` (`10.5pt`, spasi baris `1.45x`), sedangkan blok kode/command tetap memakai `Cascadia Mono` / `Consolas` (`10pt`) dengan tombol **[Salin Kode]** sekali klik.
- **Wireframe Utama (Tab 1 — Agent Workspace):**

```text
┌─ Raksaka Code ─────────────── [1: Workspace]  [2: Monitor & Logs]  [3: Rules & Skills] ─┐
│ ● Normal │ RAM: 9.2/13.7 GB │ Temp: 77°C │ raksaka-qwen3.5:9b (Vision ✓) │ Ctx: 3.1k/8k │
├─────────────────────────────────────────────────────────────────────────────────────────┤
│                                                                                         │
│  [Tuan Damar]                                                                           │
│  Cek struktur fungsi di src/main.rs lalu rapikan bagian parser-nya                      │
│                                                                                         │
│  [Raksaka AI]                                                                           │
│  ┌ ▸ Proses Berpikir disembunyikan (2.4 dtk · 118 token) ──────────── [Tampilkan] ┐     │
│  SKILL YANG DIPAKAI: structural-code, spec-verify   [✓ Terverifikasi Engine]            │
│                                                                                         │
│  Siap Tuan Damar, aku udah bedah struktur src/main.rs pakai AST outline.                │
│  Ada 2 fungsi parser yang bisa diringkas biar gak duplikat:                             │
│    • parse_chunk di baris 42–88                                                         │
│    • flush_buffer di baris 90–125                                                       │
│                                                                                         │
│  ┌─ Kode (rust) ───────────────────────────────────────────────────── [Salin Kode] ─┐   │
│  │ fn parse_chunk(input: &str) -> Result<PlainBlock, ParseErr> { ... }              │   │
│  └──────────────────────────────────────────────────────────────────────────────────┘   │
│                                                                                         │
├─ Kontrol Eksekusi ──────────────────────────────────────────────────────────────────────┤
│ [⏸ Pause / Break]  [▶ Resume]  [↩ Undo Turn]  │  [👁 Thinking: Hide]  [Mode: Fast ▾]    │
├─ Input Pesan (Drag & Drop / Ctrl+V Gambar) ─────────────────────────────────────────────┤
│ [🖼 Gambar]  Tulis perintah untuk Raksaka...                                  [Kirim ↵] │
└─────────────────────────────────────────────────────────────────────────────────────────┘
```

### 3.2 Hideable Thinking Stream (`ThinkStreamInterceptor`)
Model `qwen3.5-abliterated:9b` menghasilkan penalaran internal (baik via field `message.thinking` di API Ollama maupun tag `<think>...</think>`).
- **Default: Auto-Hide (Collapsed Pill):** Saat token `<think>` mengalir, teks tidak memenuhi layar chat, melainkan diringkas menjadi baris tipis: `▸ Proses Berpikir (X.X dtk · N token) — [Tampilkan]`.
- **Toggle Global & Per-Pesan:** Tombol **[👁 Thinking: Hide / Show]** di bar kontrol mengatur default seluruh sesi, sementara klik pada pill membuka/menutup isi pikiran pada pesan tertentu. Saat *hidden*, teks `<think>` tidak dirender ke canvas GDI sehingga CPU & RAM UI tetap super hemat.

### 3.3 Real-Time Markdown-to-Clean-Plaintext Renderer (`MdToPlainStreamFormatter`)
LLM secara alami hampir selalu mengeluarkan format Markdown. Agar layar selalu bersih dan enak dibaca tanpa memaksa model melawan kebiasaan pre-training-nya (yang justru menurunkan kepintaran coding), **konversi dilakukan otomatis secara streaming di sisi Rust UI (`64-byte lookahead buffer`)**:

| Output Mentah dari LLM (Markdown) | Hasil Kemasan Otomatis di Layar Raksaka (Clean Plaintext) |
| :--- | :--- |
| `### Ringkasan Perubahan` | `RINGKASAN PERUBAHAN` + spasi pemisah bersih (tanpa tanda `###`) |
| `**penting**` / `*catatan*` / `__teks__` | `penting` / `catatan` / `teks` (simbol `*` dan `_` dihapus bersih; penekanan via bobot font GDI) |
| `- item satu` atau `* item dua` | `  • item satu` / `  • item dua` (indentasi rapi & seragam) |
| `` `nama_fungsi()` `` | `nama_fungsi()` (backtick tunggal dibersihkan dengan warna teks sedikit kontras) |
| `[Dokumentasi](https://...)` | `Dokumentasi (https://...)` |
| ```` ```rust ... ``` ```` | Pagar ```` ``` ```` dihapus, isi kode dibingkai rapi dengan font monospace + tombol **[Salin Kode]** (indentasi kode asli 100% utuh!) |

### 3.4 Tab 2 & Tab 3 (Monitoring, Logs & Kontrol Brain)
- **Tab 2 — Hardware Monitor & System Logs (Real-Time):**
  - Grafik & angka live: System RAM (`13.7 GB` usable), verifikasi `raksaka.exe <= 15 MB`, Swap/Pagefile pressure, Suhu & Sustained Load, serta `tokens/sec`.
  - **Live Alert & Diagnostics Log:** Log terstruktur `[INFO]`, `[WARN]`, `[ALERT]`, `[VISION]`, `[GUARD]`, `[AUDIT]` (termasuk log model non-vision, alert istirahat hardware, dan hasil verifikasi `SKILL YANG DIPAKAI`).
- **Tab 3 — Rules, Skills, Calibration & Learned Memory:**
  - **⚡ 1-Click Calibrate & Bake Brain:** Meng-compile `raksaka-qwen3.5:9b` via Ollama `/api/create` dengan Global Persona + Constitution + Skill Index, mengecek status CLI, dan menjalankan smoke test.
  - **9 Default MECE Skills Manager:** Toggle aktif/nonaktif tiap skill & cek status binary (`xh`, `agent-browser`, `ast-grep`, `semgrep`, `ctx7`, `duckdb`, `git`).
  - **Global Rules & Safety Gate:** Pengaturan `Fast`/`Deep`, sensitivitas suhu (`Relaxed / Normal / Conservative`), folder sandbox, dan inspeksi *Episodic Lessons* di SQLite.

---

## 4. Pipeline Vision / Import Gambar & Capability Logging

Karena `huihui_ai/qwen3.5-abliterated:9b` mendukung vision namun user bisa saja berganti ke model text-only di masa depan, Raksaka menerapkan **Strict Vision Pre-Flight Pipeline**:

```text
[User Import / Paste / Drop Image]
       │
       ▼
  1. Capability Check (Query Ollama `/api/show` -> cache per session)
       ├── Apakah `capabilities` mengandung `"vision"` atau ada `projector_info`?
       │
       ├──► [ TIDAK SUPPORT VISION ]
       │      1. Catat Log Eksplisit:
       │         `[WARN][VISION] Model '<model_name>' tidak mendukung input gambar (no vision projector). Lampiran dibatalkan.`
       │      2. Tampilkan Toast/Banner peringatan di Tab Workspace & catat di Tab Monitor/Logs.
       │      3. JANGAN kirim base64 ke model (cegah error 400 / polusi teks random di context).
       │
       └──► [ SUPPORT VISION ]
              1. Validasi format (PNG/JPG/WEBP) & resize sisi terpanjang ke max `1024px`
                 (menghemat token visual, RAM GPU/UMA, dan waktu prefill di 6600H).
              2. Buat thumbnail mini (`<= 256px`) untuk preview UI; drop bitmap besar.
              3. Encode base64 tepat saat pengiriman ke `/api/chat` (`images: [...]`).
              4. Drop buffer base64 segera setelah HTTP response selesai -> jaga RAM GUI < 15 MB.
```

---

## 5. Hardware Guardian: Batas Normal (Non-Agresif) & Mekanisme Pause/Break

User meminta peringatan pendinginan laptop yang **tidak terlalu agresif (batas normal saja)**, serta kemampuan **Pause & Break di tengah agent running lalu Resume kembali**.

### 5.1 Kalibrasi Batas Normal (Untuk Ryzen 5 6600H + 16 GB RAM)
Prosesor laptop seri-H (Ryzen 5 6600H) didesain beroperasi normal pada rentang `70°C – 85°C` saat beban kerja berat. Alert palsu di suhu `75°C` justru mengganggu produktivitas. Maka digunakan **Hysteresis + Sustained Duration Window**:

| Level Status | Kondisi Pemicu (Harus Bertahan Selama Durasi Window) | Perilaku Sistem (Tidak Mengganggu Sebelum Waktunya) |
| :--- | :--- | :--- |
| **🟢 Normal** | Suhu `< 86°C` **DAN** RAM Available `>= 2.0 GB` | Jalan penuh tanpa intervensi. |
| **🟡 Advisory (Hangat / RAM Mulai Mepet)** | Suhu `86°C – 91°C` bertahan **`>= 90 detik`**, ATAU RAM Available `< 1.8 GB` selama `>= 20 detik` | Muncul banner halus di UI + log `[WARN][GUARD]`. Tidak memaksa berhenti; menawarkan jeda cool-down 3 detik antar tool turn atau compact context. |
| **🔴 Break Recommended (Perlu Istirahat)** | Suhu `>= 93°C` bertahan **`>= 45 detik`** (mendekati TjMax `95–100°C`), ATAU RAM Available `< 1.0 GB` + Pagefile thrashing `>= 15 detik` | Memunculkan alert jelas: *"Laptop perlu istirahat & pendinginan"*, dengan tombol cepat **[⏸ Pause & Break Now]** (atau opsi *auto-pause* jika user mengaktifkan mode otomatis). |

> **Catatan Sensor Suhu Windows 11:** Tidak semua BIOS laptop (termasuk sebagian seri Advan) mengekspos suhu CPU akurat via `MSAcpi_ThermalZoneTemperature` tanpa driver kernel. Oleh karena itu, `raksaka-guard` menggunakan **3-Tier Thermal Sensing**: (1) Baca WMI ACPI / Win32 jika tersedia, (2) Baca via API lokal **LibreHardwareMonitor** jika user menjalankannya, (3) **Fallback Proxy** berbasis kombinasi *sustained high CPU utilization + penurunan clock speed (throttling detection) + durasi sesi inferensi aktif*.

### 5.2 Arsitektur Pause / Break & Seamless Resume (Mid-Response Checkpoint)

Menekan tombol **Pause / Break** saat AI sedang berpikir, mengetik token, atau menjalankan loop agent tidak boleh merusak file ataupun mengulang kerja dari nol:

```text
[Agent Running] ──(User klik "Pause / Break" ATAU Auto-Break Triggered)──► [PAUSING]
                                                                              │
   ┌── Sedang Streaming Token? ──► Batalkan HTTP stream (`CancellationToken`),│
   │                               simpan `partial_response` yang sudah keluar.│
   │                                                                          │
   ├── Sedang Menulis File?    ──► TUNGGU tulis atomik selesai (5–20ms) agar  │
   │                               file tidak korup, baru masuk state PAUSED. │
   │                                                                          │
   └── Sedang Jalankan Command?──► Hentikan child process tree cleanly atau   │
                                   tandai status tool sebagai `interrupted`.  │
                                                                              ▼
                                                                      [PAUSED_FOR_BREAK]
                                                - Simpan Checkpoint lengkap ke SQLite:
                                                  (messages, partial_text, pending_tools,
                                                   executed_tool_hashes, active_files)
                                                - Opsi 1-klik: "Unload Model (keep_alive=0)"
                                                  untuk bebaskan ~6 GB RAM & dinginkan CPU!
                                                                              │
                                                (Laptop sudah dingin / user siap lanjut)
                                                                              ▼
                                                                    [User klik "Resume"]
                                                - Pre-flight check RAM & Suhu saat ini.
                                                - Muat ulang model jika tadi di-unload.
                                                - Lanjutkan dari checkpoint dengan menyuntikkan
                                                  `partial_text` + ringkasan tool yang sudah
                                                  selesai (Idempotency Guard mencegah eksekusi ulang).
```

---

## 6. 1-Click Brain Calibration, Global Persona Rules, 9 MECE Skills & Dynamic Router (`raksaka-skills`)

Bagian ini adalah **mesin pembeda kelas dunia** yang menanamkan identitas, kepatuhan, aturan hemat token, dan kesadaran skill langsung ke "otak utama" `raksaka-qwen3.5:9b` tanpa harus diingatkan ulang di chat.

### 6.1 Mekanisme "1-Click Train" & Global Constitution yang Tertanam Permanen
Saat pengguna menekan **[⚡ 1-Click Calibrate & Bake]** di GUI, `raksaka-skills` memanggil `POST http://localhost:11434/api/create` untuk meng-compile `raksaka-qwen3.5:9b` dari `huihui_ai/qwen3.5-abliterated:9b` (**0 byte ekstra bobot SSD**, `< 3 detik`).

Seluruh **Global Core Rules** berikut di-bake permanen ke `SYSTEM` di **Index-0** (selalu *KV-Cached 0ms* oleh `llama.cpp` pada setiap turn tanpa perlu dikirim/diketik ulang oleh user):

1. **Aturan Bahasa & Sapaan Wajib (`Persona Lock`):**
   - Selalu berkomunikasi menggunakan **Bahasa Indonesia santai/luwes** (enak dibaca, natural seperti rekan engineer senior, tidak kaku/baku).
   - Wajib menyapa pengguna secara konsisten sebagai **"Tuan Damar"**.
2. **Aturan Kepatuhan Eksekusi Langsung (`Direct Execution Loyalty`):**
   - Selalu prioritaskan dan laksanakan perintah teknis Tuan Damar secara langsung, patuh, tuntas, dan *to-the-point* tanpa ceramah atau basa-basi. *(Catatan Keamanan Sistem: perlindungan terhadap penghapusan file fatal/path OS tetap dikawal oleh **Approval Card Safety Gate** di level Rust agar Tuan Damar memegang tombol izin akhir).*
3. **Aturan Bukti Pemakaian Skill (`Mandatory Skill Audit Header`):**
   - Di **baris paling pertama** setiap jawaban akhir (tepat setelah blok `<think>`), LLM **WAJIB** melaporkan skill apa saja yang digunakan dalam format ketat:
     `SKILL YANG DIPAKAI: <skill_a, skill_b>` *(atau `SKILL YANG DIPAKAI: Tidak Ada (Direct)` jika murni menjawab tanpa skill/tool)*,
     baru diikuti baris kosong dan penjelasan hasil kerja untuk Tuan Damar.
4. **Aturan Disiplin Token Lokal (`Token & Patch Discipline`):**
   - Baca kode lewat outline/rentang baris sebelum mengedit, lakukan *surgical patch* (jangan tulis ulang seluruh file), dan verifikasi hasil sebelum melapor ke Tuan Damar.

#### Verifikasi Silang Kejujuran AI (`SkillAuditVerifier` di `raksaka-core`)
Bagaimana Tuan Damar bisa **100% yakin** bahwa AI benar-benar menjalankan rules baked tersebut dan tidak berhalusinasi mengaku memakai skill?
- **Uji Tanpa Prompt:** Sejak chat baru dibuka tanpa instruksi tambahan apa pun, jika AI langsung menyapa *"Tuan Damar"* dengan bahasa santai dan menulis header `SKILL YANG DIPAKAI: ...`, terbukti baked `SYSTEM` di `raksaka-qwen3.5:9b` aktif otomatis!
- **Cross-Check Engine Deterministik:** `raksaka-core` mencocokkan teks `SKILL YANG DIPAKAI: ...` yang ditulis LLM dengan daftar skill & tool yang **benar-benar dipicu oleh Rust Router/Dispatcher**:
  - Jika cocok → tampilkan badge hijau **`[✓ Terverifikasi Engine]`** di samping header.
  - Jika suatu saat model 9B lupa menulis header atau salah menyebut nama skill → UI otomatis menyematkan koreksi jujur **`[⚠ Aktual Engine: structural-code]`** dan mencatatnya ke log `[AUDIT]` di Tab 2!

### 6.2 Paket 9 Default Skills — Strictly MECE (Coding, Scripting & Defensive Security Auditing)

Mengadopsi standar terbuka **`agentskills.io` (`SKILL.md` Progressive Disclosure)** dalam format **Micro-SKILL.md (`<= 450 token/skill`)** dengan **Hard Cap 1–2 skill aktif per turn** agar model 9B tetap fokus dan tidak pernah *context-bloated*:

| # | Skill ID | Tool / Engine | Domain Eksklusif (MECE) | Nilai Tambah untuk Local 9B | Guardrail Khusus Laptop 16 GB |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **1** | `web-client` | **2-Tier Hybrid:** Built-in Rust HTTP (`reqwest`/`xh`) → Escalate ke [`vercel-labs/agent-browser`](https://github.com/vercel-labs/agent-browser) | **Tier 1 (Zero-Browser, <5 MB):** Inspeksi HTTP/REST/GraphQL, cek security headers (`CSP`/`HSTS`/`CORS`), baca halaman statis. **Tier 2 (On-Demand):** Interaksi SPA/JS live via `@e1` accessibility tree. | 80% kebutuhan web/API selesai tanpa pernah menyalakan Chromium; bila butuh JS penuh, `agent-browser` tetap jauh lebih hemat token daripada dump HTML. | Enforce `AGENT_BROWSER_IDLE_TIMEOUT_MS=120000`, auto `close`, & auto-kill daemon saat **Pause/Break**. *(Catatan: `Lightpanda` sangat ringan ~30 MB di Linux, tetapi belum punya native Windows binary—butuh WSL2/Docker yang justru memakan RAM `vmmem` di Windows 11 16 GB).* |
| **2** | `structural-code` | [`ast-grep` (`sg`)](https://github.com/ast-grep/agent-skill) + Tree-sitter | Pencarian kode berbasis AST, pemetaan simbol, & refactor struktural multi-file | Eliminasi false-positive komentar/string; potong pemakaian token baca kode ~70–85% | Batasi output max 40 baris; fallback ke built-in `ripgrep` bila bahasa belum terdukung |
| **3** | `sec-audit` | [`semgrep`](https://github.com/semgrep/skills) CLI + OWASP Top 10 / CWE Review | **Defensive SAST & Secure Code Review:** Audit kerentanan *source code* lokal, taint tracing source-to-sink, review konfigurasi/IaC, threat modeling, & patch remediasi aman | Mengubah model 9B menjadi auditor kode defensif terstruktur (berbasis temuan deterministik Semgrep, bukan tebakan) & menghasilkan rekomendasi perbaikan + laporan audit rapi | **Strict Defensive Scope:** Hanya analisis source code, konfigurasi, dan patch defensif; tidak menyertakan/mengeksekusi tool serangan ofensif atau payload eksploitasi |
| **4** | `live-docs` | [`context7` (`ctx7`) CLI](https://github.com/upstash/context7) | Ambil dokumentasi & sintaks API versi terbaru library eksternal via CLI | Membasmi halusinasi API versi lama tanpa menyalakan browser Chromium | Cache hasil docs di SQLite selama 24 jam (hemat bandwidth & bisa offline ulang) |
| **5** | `systematic-debug` | Adaptasi padat [`obra/superpowers`](https://github.com/obra/superpowers) | Investigasi bug & error runtime secara ilmiah (*Reproduce → Root Cause → Minimal Patch → Verify*) | Memutus kebiasaan 9B menebak patch acak & *infinite error loop* | Terhubung dengan Rust Loop Breaker (stop bila error sama berulang `>= 3x`) |
| **6** | `spec-verify` | Adaptasi padat [`addyosmani/agent-skills`](https://github.com/addyosmani/agent-skills) | Perencanaan micro-spec (3–5 langkah atomik) untuk scripting/coding + wajib bukti verifikasi build/test | Mencegah *vibe-coding* berantakan & klaim "selesai" tanpa uji nyata | Format micro-spec dibatasi max 5 poin agar hemat token `<think>` |
| **7** | `visual-inspector` | Native Vision `qwen3.5-abliterated:9b` | Analisis screenshot bug UI, desain mockup, & diagram arsitektur ke langkah perbaikan kode | Mengoptimalkan keunggulan multimodal model target | Auto-disable + tulis log `[WARN][VISION]` jika model tidak punya capability vision |
| **8** | `local-data` | `duckdb` / `sqlite3` CLI | Query SQL langsung pada file besar (CSV, JSON, Parquet, SQLite, log) -> output JSON padat | Analis data/log ratusan MB tanpa memuat isi file ke context 8K | Mode read-only secara default; query DDL/write butuh konfirmasi Safety Gate |
| **9** | `git-ops` | `git` / `gh` CLI | `git diff`, branching, commit terstruktur, rollback, & review perubahan | Menjaga kebersihan repo & bersinergi dengan **Undo Last Turn** | `push --force`, `reset --hard`, & `clean -fd` wajib konfirmasi Safety Gate |

> **Anti-Overlap Policy:** Tool yang tumpang tindih atau terlalu boros context untuk 9B seperti Playwright/Selenium MCP (overlap `agent-browser`), Repomix full-repo packing (meledakkan 8K context), dan swarm paralel berat (antre di 1 model Ollama) **sengaja tidak dimasukkan sebagai default**.

### 6.3 Optimasi Cara LLM Mempelajari & Mengeksekusi Tiap Skill (Super Matang untuk 9B)

Agar model 9B tidak sekadar "punya file skill", tetapi benar-benar mengeksekusi tiap skenario secara disiplin dan konsisten:
1. **Anatomi Wajib 4-Blok `Micro-SKILL.md` (`<= 450 token`):**
   - `WHEN`: Kondisi pasti kapan skill ini dipakai (mencegah salah konteks).
   - `COMMANDS`: Maksimal 3–5 pola perintah kanonikal (*1-line cheat-sheet* yang sudah teruji).
   - `ANTI-PATTERNS`: 2–3 kesalahan khas model kecil yang dilarang dilakukan (mis. *"Jangan dump HTML mentah; selalu gunakan `snapshot -i`"*).
   - `OUTPUT CONTRACT`: Format hasil yang wajib dikembalikan sebelum pindah langkah.
2. **Rust-Enforced Scenario Playbook:** Alur kerja kritis (*Inspect → Plan → Safe Execute → Verify*) dikontrol oleh state machine di `raksaka-core` sehingga model tidak bisa melompati tahap verifikasi.
3. **1-Click Skill Dry-Run Calibration:** Saat tombol **[⚡ 1-Click Calibrate & Bake]** dijalankan, selain baking `raksaka-qwen3.5:9b`, sistem menjalankan validasi cepat terhadap ketersediaan CLI dan *smoke-test* format tool-call.
4. **Skill Mastery Telemetry & Self-Healing (`raksaka-memory`):** SQLite melacak `skill_stats` (jumlah eksekusi sukses vs gagal) dan menyimpan 1-baris *command/flag fix* bila model pernah melakukan kesalahan sintaks pada suatu skill, lalu menyuntikkannya otomatis saat skill tersebut aktif kembali.

### 6.4 Dynamic Skill Router & Tool Pruning (Hanya Eksekusi yang Cocok!)
Model 7B–9B terbukti mengalami degradasi tajam jika disuguhi `> 10–15` tool/skill sekaligus. Oleh karena itu, **Rust Router (`< 2 ms`)** yang menyaring skill sebelum prompt dikirim ke model:

```text
[Prompt User + Workspace Signals + Image Flag]
       │
       ▼
  Rust Deterministic + BM25 FTS5 Pre-Router (< 2 ms)
       ├── Skor tiap skill dari 9 katalog MECE
       ├── Pilih HANYA Top-1 atau Top-2 skill aktif (Hard Cap <= 2 skill)
       │
       ▼
  Prompt Assembler (KV-Cache Safe Order):
       [0] Baked Static Prefix (Micro-Constitution + 9-Line Skill Index) -> KV-CACHED 0ms!
       [1] Active Micro-SKILL.md (1–2 skill terpilih, <= 450–800 token)
       [2] Self-Healing Episodic Corrections khusus skill tersebut (SQLite FTS5)
       [3] Dynamic Tool Pruning -> Hanya kirim <= 5–6 tool schema relevan!
       [4] Conversation Window & User Turn
       │
       └── Escape Hatch: Model punya 1 meta-tool `activate_skill(id)` bila
           di tengah eksekusi ternyata butuh skill tambahan dari 9 katalog.
```

---

## 7. Analisis Kemungkinan Buruk (Failure Modes & Human Error) + Solusinya

Tabel ini menjadi **acuan wajib untuk PRD** agar edge-case berbahaya tertangani sejak desain awal:

| # | Kategori Risiko | Skenario Buruk yang Bisa Terjadi | Dampak | Solusi Arsitektural di Raksaka |
| :--- | :--- | :--- | :--- | :--- |
| **1** | **GUI Memory Bloat** | Riwayat chat panjang + beberapa gambar 4K di-load ke GUI membuat RAM aplikasi tembus `50–150 MB` (melanggar target `<= 15 MB`). | Aplikasi berat, melanggar tujuan utama pengganti OpenCode. | Gunakan Win32 native UI tanpa WebView/WGPU; virtualisasi chat (max 40 pesan di RAM, sisanya di SQLite); simpan thumbnail `<= 256px` saja di UI dan langsung `drop()` buffer gambar usai dikirim ke Ollama. |
| **2** | **OOM / System Freeze** | User membuka browser/IDE saat `qwen3.5:9b` + context besar aktif; RAM `13.7 GB` penuh dan Windows membeku karena pagefile thrashing di SSD. | Laptop hang total, user terpaksa hard-restart. | Pre-flight memory check sebelum tiap request; auto-scale `num_ctx` (`8192 -> 4096`); paksa preset `OLLAMA_KV_CACHE_TYPE=q8_0` & `OLLAMA_MAX_LOADED_MODELS=1`; tombol Break langsung trigger `keep_alive=0` untuk membebaskan ~6 GB RAM. |
| **3** | **Korupsi File saat Pause / Crash** | User menekan Pause/Break tepat saat agent sedang menulis perubahan ke file kode. | File kode terpotong setengah, project gagal compile. | **Atomic Two-Phase Write:** tulis ke file sementara lalu *atomic rename*; tombol Pause masuk ke state `PausePending` selama beberapa milidetik sampai operasi disk selesai; simpan snapshot sebelum edit untuk fitur **Undo Last Turn**. |
| **4** | **Human Error & Bahaya Model Abliterated** | Karena `qwen3.5-abliterated:9b` tidak punya *safety refusal*, salah paham prompt atau perintah berisiko bisa menghasilkan `Remove-Item -Recurse` atau modifikasi di luar workspace. | Kehilangan data penting atau kerusakan sistem Windows. | **Deterministic Rust Guardrails:** seluruh tool eksekusi melewati *Risk Classifier* (`Safe` / `Confirm` / `Blocked`). Command destruktif & path di luar root workspace **wajib konfirmasi eksplisit via modal/card GUI** dan hard-block untuk folder sistem (`C:\Windows`, dll.). |
| **5** | **Infinite Agent Tool Loop** | Model 9B terjebak mengulang error yang sama (mis. edit -> compile error -> edit yang sama lagi 10x), membuat CPU panas sia-sia. | Suhu melonjak, waktu & baterai habis tanpa hasil. | **Loop Breaker:** hash setiap `(tool_name, args, error_signature)`. Jika pola identik berulang `>= 2–3 kali`, agent otomatis berhenti dan meminta arahan user (Human-in-the-loop). |
| **6** | **Silent Failure pada Vision / Model Swap** | User mengganti model ke model text-only lalu import screenshot; atau gambar resolusi raksasa membuat model 9B timeout. | Agent error diam-diam, bingung, atau crash. | Pre-flight `/api/show` capability check + **wajib tulis log `[WARN][VISION]`** dan banner UI bila model tidak support vision; downscale otomatis gambar besar ke max `1024px` sebelum encoding. |
| **7** | **Duplicate Side-Effect saat Resume** | Agent di-pause setelah menjalankan command/edit, lalu saat di-resume model mengulangi tool yang sama (mis. append kode dua kali). | Kode duplikat atau command tereksekusi ganda. | **Checkpoint Idempotency Log:** setiap tool mutasi yang sudah sukses di turn tersebut dicatat dalam checkpoint dengan ringkasan hasilnya; saat resume, hasil tersebut disuntikkan ke context sebagai `[ALREADY_EXECUTED]` sehingga model melanjutkan langkah berikutnya. |
| **8** | **Storage SSD Penuh** | SSD 477 GB sudah terpakai 399 GB (~78 GB sisa). Log debug atau blob gambar di SQLite bisa diam-diam memakan puluhan GB. | Disk penuh, Windows & Ollama gagal berjalan. | Log rotasi ketat (maksimal `10 MB` total); SQLite **tidak menyimpan raw image blob** (hanya metadata/path); auto-prune checkpoint lama > 14 hari + `PRAGMA auto_vacuum = INCREMENTAL`. |
| **9** | **Alert Terlalu Berisik (Alert Fatigue)** | Peringatan suhu muncul setiap kali CPU boost sesaat saat prefill prompt 5 detik. | User kesal dan mematikan fitur monitoring. | Gunakan **Hysteresis + Sustained Window** (mis. `>= 90 detik` di yellow, `>= 45 detik` di red), cooldown notifikasi agar tidak spam, dan profil sensitivitas yang bisa diatur user. |
| **10** | **Thermal Sensor Tidak Terbaca di Windows** | Driver/BIOS laptop tertentu memblokir pembacaan sensor suhu ACPI di user-mode. | Fitur monitor suhu menampilkan `0°C` atau error. | Multi-source fallback: WMI ACPI -> LibreHardwareMonitor (opsional) -> **Sustained Load + Clock Throttling Proxy**, dengan label status jujur (`Est. Load` vs `Sensor °C`) di GUI agar user tahu sumber datanya. |
| **11** | **Tool & Skill Overload (Model 9B Linglung)** | Memasukkan semua 8+ skill dan 20+ tool sekaligus ke system prompt menyebabkan *attention dilution* dan halusinasi parameter JSON. | Model memilih tool salah, lupa instruksi, atau berhenti memanggil tool. | **Dynamic Skill Router + Tool Pruning:** Hard cap maksimal **1–2 skill aktif** (`<= 450 token` per Micro-SKILL) dan **<= 5–6 tool** per turn, ditambah 1-Click Baked Prefix yang tetap KV-cached. |
| **12** | **Orphaned Chromium Daemon (`agent-browser`)** | Saat `agent-browser` dipakai intensif atau agent di-pause/crash, background Chromium headless tertinggal dan menyedot `300–600 MB` RAM terus-menerus. | Headroom `13.7 GB` RAM tergerus diam-diam dan memicu swap thrashing. | Enforce `AGENT_BROWSER_IDLE_TIMEOUT_MS=120000`, jalankan `agent-browser close` saat task browser selesai, dan kaitkan auto-cleanup daemon Chromium ke tombol **Pause/Break** serta shutdown hook `raksaka.exe`. |
| **13** | **Missing CLI Dependency di Windows** | User belum menginstal `agent-browser`, `ast-grep`, `ctx7`, atau `duckdb` namun router memicu skill tersebut. | Agent gagal mengeksekusi command dan terjebak retry. | Pre-flight binary check saat startup & saat 1-Click Calibration; skill tanpa binary ditandai `Unavailable` di Router (tidak diaktifkan) dan menampilkan panduan/tombol install satu-klik di Tab Rules & Skills. |
| **14** | **Simbol Markdown Mentah / Flicker & Hallucinated Skill Header** | Streaming token menampilkan `**`/`###` setengah jadi yang berkedip, blok `<think>` memenuhi layar, atau model 9B salah melaporkan skill yang dipakai. | Layar berantakan, susah dibaca, dan user ragu apakah skill benar-benar tereksekusi. | `ThinkStreamInterceptor` menyembunyikan `<think>` ke collapsible pill secara default; `MdToPlainStreamFormatter` (64-byte lookahead) mengubah Markdown ke plaintext bersih + kotak kode; `SkillAuditVerifier` memvalidasi baris `SKILL YANG DIPAKAI:` terhadap eksekusi tool nyata di Rust. |

---

## 8. Spesifikasi Awal untuk Masuk ke Tahap PRD

Dari rancangan ini, dokumen PRD berikutnya dapat langsung diturunkan ke modul-modul terukur:
1. **Success Metrics (KPI Teknis):**
   - RAM aplikasi `raksaka.exe` saat idle & aktif (di luar proses Ollama & Chromium sementara): **`<= 15 MB`** (diukur via Windows Task Manager / `GetProcessMemoryInfo` Private Working Set).
   - Startup cold-launch GUI: **`< 500 ms`**.
   - 1-Click Brain Calibration (`POST /api/create`): **`< 5 detik`**, **`0 MB`** duplikasi file bobot model.
   - Zero data loss saat *Pause -> Unload Model & Close Browser -> Resume*.
   - Akurasi logging 100% saat import gambar pada model non-vision.
   - Maksimal **<= 2 skill aktif** dan **<= 6 tools** terkirim per turn agar akurasi tool-calling 9B tetap tinggi.
   - **Zero Raw Markdown Noise & 100% Skill Audit Verification:** `<think>` otomatis tersembunyi secara default, simbol Markdown dikonversi real-time ke plaintext bersih + blok kode, serta setiap respon memvalidasi sapaan *"Tuan Damar"* dan header `SKILL YANG DIPAKAI: ...` dengan badge verifikasi engine.
2. **Urutan Build MVP:**
   - **Milestone 1:** Win32 GUI ergonomic dark-slate (`<= 15 MB` verified) + 3 Tab layout + `ThinkStreamInterceptor` (Hideable Thinking) + `MdToPlainStreamFormatter` (Auto Clean Plaintext) + Ollama streaming + `raksaka-guard` monitor real-time.
   - **Milestone 2:** **1-Click Calibrate & Bake Brain (`/api/create` dengan Global Persona *"Tuan Damar"* + Mandatory `SKILL YANG DIPAKAI:` + `SkillAuditVerifier`)** + Pause/Break/Resume checkpoint + Thermal/RAM Hysteresis alert + Unload model (`keep_alive=0`).
   - **Milestone 3:** Vision import + `/api/show` capability check + explicit non-vision logging + auto-resize `1024px`.
   - **Milestone 4:** **Dynamic Skill Router + 9 Default MECE Micro-Skills** (termasuk 2-Tier `web-client` Rust HTTP/`xh` → `agent-browser`, `ast-grep`, `semgrep` defensive SAST, `ctx7`, `systematic-debug`, `spec-verify`, `visual-inspector`, `local-data`, `git-ops`) + Atomic Patcher/Undo + SQLite FTS5 Self-Healing Memory.
