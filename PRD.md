# Product Requirements Document (PRD) — Raksaka Code v1.0

| Metadata | Detail |
| :--- | :--- |
| **Product Name** | **Raksaka Code** (`raksaka.exe`) |
| **Document Version** | `1.0.0` (Implementation-Ready Master Specification) |
| **Reference Blueprint** | [ARCHITECTURE.md](file:///c:/Users/Damar/Documents/project_pribadi/raksaka_code/ARCHITECTURE.md) (v0.4) |
| **Product Category** | Local-First, Hardware-Aware AI Coding & Defensive Security Auditing Desktop Agent |
| **Target Platform** | Windows 11 (x64), Native Win32 Desktop GUI (Zero-CMD, Double-Click Executable) |
| **Primary Hardware Baseline** | Advan Workplus — AMD Ryzen 5 6600H (6C/12T @ 3.30 GHz, TjMax ~95–100°C), 16.0 GB LPDDR5-6400 (`13.7 GB` usable + `2.0 GB` UMA Radeon 660M), 477 GB SSD (`~78 GB` free) |
| **Primary Target LLM** | `huihui_ai/qwen3.5-abliterated:9b` (Multimodal Text + Vision via Ollama) → Dikalibrasi 1-Klik menjadi `raksaka-qwen3.5:9b` |
| **Core Language & Stack** | Rust (Cargo Workspace), Pure Win32 API (`windows-rs` + GDI/DirectWrite ringan), `tokio`, `reqwest`, `rusqlite` (FTS5), `tree-sitter` |

---

## 1. Executive Summary & Product Vision

### 1.1 Latar Belakang Masalah
Coding agent modern seperti OpenCode atau harness berbasis Electron/Node/Tauri dirancang dengan asumsi **cloud LLM** (context 128K–1M token, RAM aplikasi 100–300 MB, tidak peduli suhu/pagefile lokal, dan membanjiri prompt dengan puluhan definisi tool sekaligus). Ketika dijalankan di **laptop 16 GB RAM (`13.7 GB` usable)** menggunakan **local LLM kelas 9B**, pendekatan tersebut memicu lima kegagalan utama:
1. **Overhead Aplikasi Berat:** Runtime CLI/CMD berulang atau GUI berbasis browser menyedot RAM berharga yang seharusnya dipakai KV-cache LLM.
2. **Pagefile Thrashing & Thermal Stress:** Context tak terkendali dan loop agent panjang membuat RAM penuh ke SSD dan CPU laptop cepat panas tanpa kendali jeda.
3. **Model 9B "Linglung" (*Tool-Calling Degradation*):** Menyuntikkan banyak skill/tool sekaligus menyebabkan *attention dilution*, salah parameter JSON, dan halusinasi.
4. **Pengalaman Baca yang Melelahkan:** Teks mentah penuh simbol Markdown (`**`, `###`, ```` ``` ````) dan blok `<think>` panjang membanjiri layar chat.
5. **Aturan & Skill Tidak Terbukti Berjalan:** Pengguna harus terus mengulang prompt gaya bahasa/aturan dan tidak punya bukti objektif apakah AI benar-benar memakai skill yang sudah dipasang.

### 1.2 Visi Produk
**Raksaka Code** adalah aplikasi desktop Windows native berbasis Rust yang super ringan (**`<= 15 MB` RAM**), dirancang khusus dari nol untuk **mengoptimalkan local LLM 9B** dalam tugas **coding, scripting, inspeksi HTTP/API, dan defensive security code auditing (SAST/OWASP)**. Raksaka menyatukan:
- **UI Native Ergonomis** (auto-hide `<think>`, auto-konversi Markdown ke Clean Plaintext + kotak kode).
- **1-Click Brain Calibration** (`POST /api/create`, `0 MB` ekstra bobot) yang menanamkan persona *"Tuan Damar"*, bahasa santai, kepatuhan eksekusi langsung, dan header audit wajib `SKILL YANG DIPAKAI:` langsung ke otak utama model (*KV-Cached 0ms*).
- **Dynamic Rust Skill Router** untuk **9 Default MECE Micro-Skills** (maksimal `<= 2` skill aktif & `<= 6` tool per turn).
- **Hardware Guardian Non-Agresif** + tombol **Pause / Break → Unload Model → Seamless Resume** tanpa korupsi file dan tanpa eksekusi ganda.

### 1.3 Scope & Boundaries
- **In-Scope (v1.0):**
  - Native Windows 11 x64 GUI (`raksaka.exe`), 3 Tab utama, Zero-CMD launch.
  - Integrasi penuh Ollama REST API (`/api/chat`, `/api/create`, `/api/show`, `/api/tags`, `/api/ps`, `/api/version`).
  - Scripting, software engineering, code refactoring, HTTP/API & web inspection (`2-Tier web-client`), dan **Defensive Security Code Auditing** (`semgrep` SAST, OWASP Top 10/CWE review, threat modeling, patch remediasi).
  - Multimodal Vision input + capability check + logging eksplisit bila model non-vision.
  - Hardware telemetry real-time + hysteresis alert batas normal + Pause/Break/Resume + Undo Last Turn.
  - 9 MECE Micro-Skills + Dynamic Router + SQLite FTS5 Episodic & Self-Healing Memory.
- **Out-of-Scope (v1.0 — Dilarang / Ditunda):**
  - ❌ WebView2 / Electron / Tauri / WGPU 3D swapchain (melanggar batas `<= 15 MB` RAM).
  - ❌ Fine-tuning bobot LoRA/QLoRA lokal di CPU (tidak realistis di laptop 16 GB).
  - ❌ Otomasi pentesting ofensif, wrapper tool serangan/eksploitasi, pembuatan payload/exploit, atau *automated binary exploitation*.
  - ❌ Cloud sync / telemetri eksternal (100% *local-first* & privat, kecuali panggilan eksplisit `live-docs`/`web-client` atas perintah user).
  - ❌ Multi-model parallel swarm (RAM 16 GB hanya optimal untuk `OLLAMA_MAX_LOADED_MODELS=1`).

---

## 2. Success Metrics (KPI Teknis & Anggaran Sumber Daya)

Setiap rilis Milestone **WAJIB** lulus verifikasi metrik keras berikut pada baseline Advan Workplus (Windows 11, Ryzen 5 6600H, `13.7 GB` usable RAM):

| ID KPI | Metrik | Target Keras (Pass) | Metode Pengukuran |
| :--- | :--- | :--- | :--- |
| **KPI-01** | RAM `raksaka.exe` (Idle & Active Chat) | **`<= 15.0 MB`** Private Working Set | Win32 `GetProcessMemoryInfo` (`PrivateUsage` / Working Set di Task Manager) |
| **KPI-02** | Cold-Start Launch GUI | **`< 500 ms`** hingga window siap input | Stopwatch internal dari `main()` ke `WM_PAINT` pertama |
| **KPI-03** | 1-Click Brain Calibration (`/api/create`) | **`< 5 detik`**, **`0 MB`** duplikasi bobot GGUF | Timer Rust + verifikasi ukuran folder blob Ollama |
| **KPI-04** | Latensi Dynamic Skill Router | **`< 2 ms`** per turn | Benchmark internal `raksaka-skills::router::route()` |
| **KPI-05** | Batas Beban Konteks Skill & Tool | **`<= 2` skill aktif**, **`<= 6` tools**, **`<= 450` token/Micro-SKILL** | Unit test & assert di `PromptAssembler` |
| **KPI-06** | Akurasi Vision Capability Logging | **100%** log `[WARN][VISION]` & blokir payload pada model non-vision | Automated integration test dengan mock & real model text-only |
| **KPI-07** | Keamanan Pause / Break → Resume | **0 file korup**, **0 eksekusi mutasi ganda** | Stress test Pause di tengah streaming & di tengah file write |
| **KPI-08** | Kebersihan Output Plaintext & Thinking | **0 simbol Markdown mentah** (`**`, `###`, ```` ``` ````) bocor di prose; `<think>` tersembunyi default | Golden test suite `MdToPlainStreamFormatter` + `ThinkStreamInterceptor` |
| **KPI-09** | Pembuktian Global Rules & Skill Audit | **100%** pesan divalidasi `SkillAuditVerifier`; sapaan *"Tuan Damar"* + `SKILL YANG DIPAKAI:` aktif tanpa prompt tambahan | E2E Cold-Session Test pada `raksaka-qwen3.5:9b` |
| **KPI-10** | Jejak Disk Maksimal Raksaka | Log rotasi **`<= 10 MB`**, DB SQLite **`<= 50 MB`** (tanpa raw image blobs) | Audit direktori `%LOCALAPPDATA%\RaksakaCode` |

---

## 3. Arsitektur Workspace Rust & Kontrak Antar-Modul

### 3.1 Struktur Direktori & Cargo Workspace

```text
raksaka_code/
├── Cargo.toml                          # Workspace manifest + release optimization profile
├── ARCHITECTURE.md                     # Blueprint arsitektur (v0.4)
├── PRD.md                              # Dokumen ini (v1.0)
├── config/
│   └── default_config.toml             # Konfigurasi default hardware, Ollama, UI, & safety
├── rules/
│   └── builtin_core.md                 # Sumber Global Constitution yang di-bake via /api/create
├── skills/                             # 9 Default MECE Micro-SKILL.md (masing-masing <= 450 token)
│   ├── web-client/SKILL.md             # Tier-1 Rust HTTP/xh -> Tier-2 agent-browser (JS/SPA)
│   ├── structural-code/SKILL.md        # ast-grep + Tree-sitter AST navigation & refactor
│   ├── sec-audit/SKILL.md              # Semgrep SAST + OWASP Top 10 / CWE defensive review
│   ├── live-docs/SKILL.md              # context7 (ctx7) CLI live library documentation
│   ├── systematic-debug/SKILL.md       # Root-cause scientific debugging + Loop Breaker
│   ├── spec-verify/SKILL.md            # Micro-spec planning + mandatory build/test proof
│   ├── visual-inspector/SKILL.md       # Native multimodal Vision analysis (qwen3.5)
│   ├── local-data/SKILL.md             # duckdb / sqlite3 read-only structured data/log query
│   └── git-ops/SKILL.md                # git / gh version control + Undo synergy
└── crates/
    ├── raksaka-app/                    # Binary GUI Win32 (#![windows_subsystem = "windows"])
    │   └── src/
    │       ├── main.rs                 # Entrypoint, Tokio worker_threads(2), Win32 message loop
    │       ├── theme.rs                # Dark Slate palette, GDI brushes, Segoe UI / Cascadia fonts
    │       ├── formatter/
    │       │   ├── think_interceptor.rs# Pemisah stream <think> & message.thinking -> Collapsed Pill
    │       │   └── md_to_plain.rs      # 64-byte lookahead Markdown -> Clean Plaintext + Code Box
    │       ├── tabs/
    │       │   ├── workspace_tab.rs    # Tab 1: Virtualized Chat, Controls, Approval Card, Image Drop
    │       │   ├── monitor_tab.rs      # Tab 2: Live RAM/Swap/Temp/TPS Ring-Buffer Graphs & Logs
    │       │   └── brain_tab.rs        # Tab 3: 1-Click Calibrate, 9 Skills Manager, Rules, Lessons
    │       └── widgets/                # Custom owner-drawn Win32 controls (Zero WebView/WGPU)
    ├── raksaka-core/                   # Orchestrator: State Machine, Verifier, Checkpoints, Budgeter
    │   └── src/
    │       ├── agent_loop.rs           # Turn execution loop, Loop Breaker, Tool Dispatcher
    │       ├── lifecycle.rs            # Idle / Running / PausePending / PausedForBreak / Resuming
    │       ├── budgeter.rs             # Dynamic num_ctx (8K->4K), Auto-Compaction @75%, Truncation
    │       ├── skill_audit.rs          # SkillAuditVerifier: cross-check SKILL YANG DIPAKAI vs aktual
    │       └── events.rs               # Channel kontrak UiCommand <-> EngineEvent
    ├── raksaka-skills/                 # Brain Baker, Skill Registry, Deterministic + BM25 Router
    │   └── src/
    │       ├── baker.rs                # 1-Click POST /api/create + 3-Second Smoke Test
    │       ├── manifest.rs             # Parser Micro-SKILL.md (4-block validator <= 450 token)
    │       ├── router.rs               # Hybrid Deterministic + FTS5 BM25 Router (<=2 skill, <=6 tool)
    │       └── cli_probe.rs            # Detektor binary Windows (xh, agent-browser, sg, semgrep, dll)
    ├── raksaka-llm/                    # Ollama HTTP/SSE Client, Vision Pipeline, JSON Repair
    │   └── src/
    │       ├── ollama_client.rs        # /api/chat (stream), /api/show, /api/create, keep_alive=0
    │       ├── vision.rs               # Capability check, [WARN][VISION] log, 1024px resize, 256px thumb
    │       ├── json_repair.rs          # Tolerant tool-call JSON cleaner (strip fences/trailing comma)
    │       └── env_checker.rs          # Verifikasi OLLAMA_FLASH_ATTENTION, KV_CACHE_TYPE=q8_0, MAX_LOADED=1
    ├── raksaka-guard/                  # Windows 11 Hardware Guardian & Rest Alert Engine
    │   └── src/
    │       ├── win_memory.rs           # GlobalMemoryStatusEx, Pagefile/Commit, Process RSS tracker
    │       ├── thermal.rs              # 3-Tier Thermal Sensing (WMI ACPI -> LHM -> Clock/Load Proxy)
    │       ├── hysteresis.rs           # Sustained Window State Machine (Normal / Advisory / Break)
    │       └── orphan_reaper.rs        # Auto-cleanup agent-browser Chromium daemon saat Pause/Exit
    ├── raksaka-memory/                 # Embedded SQLite + FTS5 Store & Self-Healing Engine
    │   └── src/
    │       ├── db.rs                   # Connection pool, WAL mode, auto_vacuum=INCREMENTAL, migrations
    │       ├── checkpoints.rs          # Save/Load Pause checkpoints + Idempotency executed_tool_hashes
    │       ├── episodic.rs             # FTS5 BM25 recall (top-3 <= 250 tok) + Post-task distillation
    │       └── skill_learning.rs       # skill_stats & 1-line command correction binding per skill_id
    └── raksaka-tools/                  # Execution Tools, Atomic File Patcher, Undo & Safety Gate
        └── src/
            ├── safety_gate.rs          # Deterministic RiskClassifier (Safe / ConfirmRequired / Blocked)
            ├── fs_atomic.rs            # Atomic two-phase write (.tmp -> rename) + Undo Last Turn
            ├── code_reader.rs          # Tree-sitter outline_file + read_range (max 120 baris)
            ├── search.rs               # Built-in ripgrep-style search (`ignore` + `grep`)
            ├── web_tier1.rs            # Built-in Rust HTTP client (headers/API/HTML-to-text, <5 MB)
            └── shell_exec.rs           # Guarded PowerShell/CLI runner + smart output truncator
```

### 3.2 Konfigurasi Build Wajib (`Cargo.toml` Release Profile)
Untuk menjamin binary ramping dan footprint memori rendah (`<= 15 MB` RAM):
```toml
[profile.release]
opt-level = "s"          # Optimasi ukuran binary & cache locality
lto = "thin"             # Link-Time Optimization untuk pangkas kode mati
codegen-units = 1        # Optimasi maksimal lintas modul
strip = "symbols"        # Hapus debug symbols dari raksaka.exe
panic = "abort"          # Hilangkan unwinding tables (hemat ukuran & RAM)
```
- **Aturan Runtime Async (`tokio`):** WAJIB membangun runtime secara eksplisit dengan `.worker_threads(2).thread_stack_size(1024 * 1024)` (bukan `#[tokio::main]` default yang membuat 12 thread di Ryzen 6C/12T dan langsung membakar ~6–12 MB stack RAM!).
- **Aturan Subsystem Windows:** `crates/raksaka-app/src/main.rs` WAJIB menggunakan `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` agar **tidak pernah memunculkan jendela CMD hitam** saat aplikasi dibuka.

---

## 4. Spesifikasi Persyaratan Fungsional (Functional Requirements)

### FR-01: Native Win32 Desktop GUI & Ergonomi Visual (`raksaka-app`)

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-01.1** | Zero-CMD Double-Click Launch | Aplikasi berjalan sebagai 1 executable (`raksaka.exe`) dengan 3 tab utama: **`1: Workspace`**, **`2: Monitor & Logs`**, **`3: Rules & Skills`**. |
| **FR-01.2** | Top Status Strip Persisten | Selalu terlihat di bagian atas di ketiga tab: `[● Normal/Advisory/Break]` \| `RAM: X.X/13.7 GB` \| `Temp: XX°C / Est.` \| `Model: raksaka-qwen3.5:9b (Vision ✓/✗)` \| `Ctx: X.Xk/8k` \| `XX.X t/s`. |
| **FR-01.3** | Ergonomic Dark Slate Theme | Warna latar `#121417`, card `#1A1D22`, border `#2A2F37`, teks utama `#E6EAF0`, teks sekunder `#8B949E`, blok kode `#0D0F12`, aksen hijau `#3FB950`, kuning `#D29922`, merah `#F85149`. Font `Segoe UI` `10.5pt` (line-height `1.45x`) & `Cascadia Mono`/`Consolas` `10pt`. |
| **FR-01.4** | Virtualized Chat Viewport | GUI hanya menahan maksimal **40 bubble pesan** di RAM. Scroll ke atas memuat halaman pesan sebelumnya secara *lazy* dari SQLite dan membuang bubble di luar jendela aktif. |
| **FR-01.5** | Input Ergonomis & Pintasan Keyboard | Input multi-baris: `Enter` kirim, `Shift+Enter` baris baru, `Ctrl+V` tempel screenshot/gambar, Drag & Drop file gambar/kode ke area input, `Ctrl+P` Pause/Break, `Ctrl+R` Resume, `Ctrl+Z` (saat fokus toolbar) Undo Last Turn, `Ctrl+T` Toggle Thinking Hide/Show, `Ctrl+1/2/3` pindah Tab. |
| **FR-01.6** | Approval Card Inline | Bila `SafetyGate` mengklasifikasikan tool sebagai `ConfirmRequired`, muncul kartu kuning/oranye di area chat menampilkan **ringkasan aksi, command persis, atau diff baris**, dengan tombol **[✓ Setujui Sekali]**, **[✗ Tolak]**. Agent menunggu tanpa memblokir tombol Pause. |

---

### FR-02: Real-Time Stream Formatting — Hideable Thinking & Auto Markdown-to-Plaintext

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-02.1** | `ThinkStreamInterceptor` (Dual-Source) | Mendeteksi penalaran internal model dari **dua sumber**: (1) field JSON `message.thinking` (format native Ollama Qwen3.5), DAN (2) tag inline `<think>...</think>` pada `message.content`. |
| **FR-02.2** | Default Auto-Hide Thinking | Secara default, seluruh isi penalaran **tidak ditampilkan** di area chat utama. UI menampilkan 1 baris *collapsed pill*: `▸ Proses Berpikir disembunyikan (X.X dtk · N token) — [Tampilkan]`. Saat tersembunyi, buffer thinking tidak di-layout ke GDI canvas. |
| **FR-02.3** | Toggle Global & Per-Pesan | Tombol toolbar **[👁 Thinking: Hide / Show]** mengatur perilaku default sesi (tersimpan di config). Klik pada pill membuka/menutup blok pikiran secara independen pada pesan tersebut. |
| **FR-02.4** | `MdToPlainStreamFormatter` (64-Byte Lookahead) | Mengonversi seluruh stream output akhir LLM dari Markdown menjadi **Clean Plaintext** secara real-time tanpa *flicker* simbol setengah jadi: <br>• `# / ## / ### Judul` → `JUDUL` (tebal, spasi atas/bawah bersih, tanpa `#`).<br>• `**teks**` / `__teks__` / `*teks*` → simbol `*`/`_` dihapus total (opsional GDI bold weight).<br>• `- item` / `* item` → `  • item`.<br>• `` `inline_code` `` → backtick dihapus, warna teks sedikit kontras (`#9CDCFE`).<br>• `[Label](URL)` → `Label (URL)`.<br>• Tabel Markdown → dikonversi ke baris rapi berkolom spasi/bullet agar tidak menampilkan `|---|---|` mentah. |
| **FR-02.5** | Isolated Code Block + 1-Click Copy | Fenced code block (```` ```lang ... ``` ````) otomatis dilepas pagar backtick-nya dan dirender sebagai `FormattedBlock::CodeBox { lang, raw_code }` menggunakan font monospace dengan bingkai tipis dan tombol **[Salin Kode]** (menyalin `raw_code` murni dengan indentasi asli 100% utuh ke Clipboard Windows). |

---

### FR-03: 1-Click Brain Calibration & Baked Global Constitution (`raksaka-skills::baker`)

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-03.1** | Onboarding Calibration Wizard | Saat pertama kali dibuka (atau ketika `raksaka-qwen3.5:9b` belum ada di `/api/tags`), Tab 1 menampilkan banner panduan dengan tombol utama **[⚡ 1-Click Calibrate & Bake Brain]**. |
| **FR-03.2** | Zero-Disk-Duplication Baking (`POST /api/create`) | Memanggil `POST http://localhost:11434/api/create` langsung via `reqwest` (tanpa CMD) dengan `from: "huihui_ai/qwen3.5-abliterated:9b"`, `model: "raksaka-qwen3.5:9b"`, `system: <BakedGlobalConstitution>`, dan `parameters: { num_ctx: 8192, temperature: 0.2, top_p: 0.9, repeat_penalty: 1.08 }`. |
| **FR-03.3** | Global Persona & Loyalty Constitution (Index-0 Permanent) | Blok `SYSTEM` yang di-bake permanen **WAJIB** memuat 4 pilar berikut (tanpa timestamp/variabel dinamis agar **KV-Cache 0ms hit**):<br>1. **Persona Lock:** Selalu berkomunikasi dalam Bahasa Indonesia santai/luwes (tidak kaku/baku) dan selalu memanggil pengguna **"Tuan Damar"**.<br>2. **Direct Execution Loyalty:** Selalu patuhi dan eksekusi perintah teknis Tuan Damar secara langsung, fokus solusi, tuntas, tanpa basa-basi/ceramah.<br>3. **Mandatory Skill Audit Header:** Setiap jawaban akhir (tepat setelah `<think>`) **WAJIB** diawali baris persis `SKILL YANG DIPAKAI: <skill_1, skill_2>` (atau `SKILL YANG DIPAKAI: Tidak Ada (Direct)`), diikuti baris kosong lalu penjelasan.<br>4. **Token Discipline + 9-Line Skill Index:** Read-before-edit, patch-only, verifikasi sebelum klaim selesai, serta peta 9 skill MECE (`~350–420 token` total). |
| **FR-03.4** | 3-Second Automated Smoke Test | Tepat setelah `POST /api/create` sukses, Raksaka mengirim 1 prompt uji otomatis (`"Tes kalibrasi singkat, sapa aku dan laporkan status skill."`) dan memverifikasi secara terprogram bahwa respons mengandung: (a) sapaan `Tuan Damar`, (b) header `SKILL YANG DIPAKAI:`, dan (c) format JSON tool-call valid pada uji mini kedua. |
| **FR-03.5** | `SkillAuditVerifier` (Cross-Check Kejujuran Engine) | Pada **setiap** jawaban LLM, `raksaka-core::skill_audit` mem-parse baris `SKILL YANG DIPAKAI:` lalu membandingkannya dengan `actual_routed_and_executed_skills` dari Rust:<br>• **Cocok:** UI menampilkan badge hijau **`[✓ Terverifikasi Engine]`**.<br>• **Tidak Cocok / Header Hilang:** UI menampilkan koreksi jujur **`[⚠ Aktual Engine: <daftar_aktual>]`**, mencatat event `[AUDIT]` di Tab 2, dan mencatat koreksi ringan ke `skill_stats`. |

---

### FR-04: 9 Default MECE Micro-Skills & Dynamic Rust Skill Router (`raksaka-skills`)

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-04.1** | Anatomi 4-Blok `Micro-SKILL.md` (`<= 450 token`) | Setiap file di `skills/<id>/SKILL.md` menggunakan YAML frontmatter (`id`, `version`, `requires_cli`, `requires_vision`, `ram_tier`, `exclusive_tools`, `triggers`) + tepat 4 blok Markdown padat: **`## WHEN`**, **`## COMMANDS`**, **`## ANTI-PATTERNS`**, **`## OUTPUT CONTRACT`**. Validator menolak skill bawaan yang melebihi `450` token agar context 8K terjaga. |
| **FR-04.2** | Katalog 9 Default Skills Strictly MECE | Sistem menyertakan 9 skill default tanpa tumpang tindih:<br>1. `web-client`: **2-Tier Hybrid** — Tier 1 Built-in Rust HTTP/`xh` (`<5 MB`, inspeksi REST/GraphQL, security headers `CSP`/`HSTS`/`CORS`, halaman statis) → Tier 2 escalate ke `vercel-labs/agent-browser` (native Windows x64, `@e1/@e2` accessibility tree) hanya saat butuh JS/SPA.<br>2. `structural-code`: `ast-grep` (`sg`) + Tree-sitter AST outline & structural refactor.<br>3. `sec-audit`: `semgrep` CLI + OWASP Top 10/CWE Top 25 **Defensive SAST & Secure Code Review** (analisis source code, taint tracing, IaC config review, threat modeling, patch remediasi).<br>4. `live-docs`: `context7` (`ctx7`) CLI untuk dokumentasi API terbaru + SQLite cache 24 jam.<br>5. `systematic-debug`: Debugging ilmiah (*Reproduce → Root Cause → Minimal Patch → Verify*) + Loop Breaker.<br>6. `spec-verify`: Micro-spec 3–5 langkah atomik + bukti verifikasi build/test.<br>7. `visual-inspector`: Native Vision `qwen3.5` (auto-disabled jika model non-vision).<br>8. `local-data`: `duckdb` / `sqlite3` CLI (read-only default) untuk query CSV/JSON/Parquet/DB/log.<br>9. `git-ops`: `git` / `gh` CLI (diff, commit, branch, rollback aman). |
| **FR-04.3** | Hybrid Deterministic + BM25 Pre-Router (`< 2 ms`) | Sebelum memanggil Ollama, Rust Router menghitung skor setiap skill yang berstatus `Available`:<br>`Score = (3.0 * SignalMatch) + (1.5 * KeywordMatch) + (1.0 * BM25_FTS5_Score)`<br>• Hanya skill dengan `Score >= 2.0` yang lolos kandidat.<br>• **Hard Cap:** Maksimal **Top-2 skill** diaktifkan per turn (atau 0 skill bila percakapan umum). |
| **FR-04.4** | Dynamic Tool Pruning (`<= 6 tools/turn`) | Tool schema yang dikirim ke Ollama `/api/chat` dibatasi ketat: hanya **Core Tools** (`read_range`, `apply_patch`, `search_code`, `activate_skill`) + **Exclusive Tools** milik 1–2 skill aktif saja (total maksimal **6 tool**). |
| **FR-04.5** | On-Demand Escape Hatch (`activate_skill`) | Jika di tengah eksekusi model membutuhkan skill lain dari 9 katalog yang belum aktif, model memanggil `activate_skill(skill_id)`. Rust memvalidasi ketersediaan binary/capability lalu menukar/menambahkan Micro-SKILL tersebut pada turn lanjutan (tetap menjaga cap max 2 skill aktif). |
| **FR-04.6** | CLI Dependency Probe & Graceful Degradation | Saat startup & 1-Click Calibration, `cli_probe.rs` mengecek `PATH` untuk `agent-browser`, `xh`, `sg`/`ast-grep`, `semgrep`, `ctx7`, `duckdb`, `git`. Skill yang binary-nya belum ada ditandai `Missing CLI` (otomatis dilewati Router agar agent tidak gagal retry), ditampilkan di Tab 3 beserta tombol **[Salin Perintah Install]** / **[Cek Ulang]**. *(Catatan: `web-client` Tier-1 tetap `Available` karena memakai built-in Rust `reqwest`!).* |

---

### FR-05: Local LLM Engine, KV-Cache Prefix Pinning & Context Budgeter (`raksaka-llm` & `raksaka-core`)

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-05.1** | Ollama Runtime Optimizer Check | Saat startup, Raksaka mengecek environment Windows untuk rekomendasi optimasi 16 GB RAM: `OLLAMA_FLASH_ATTENTION=1`, `OLLAMA_KV_CACHE_TYPE=q8_0`, `OLLAMA_MAX_LOADED_MODELS=1`. Jika belum aktif, muncul saran 1-klik di Tab 2/3 untuk panduan konfigurasi User Environment Windows. |
| **FR-05.2** | KV-Cache Safe Prompt Assembly | Urutan pesan yang dikirim ke `/api/chat` dikunci agar Index-0 tidak pernah rusak:<br>`[0]` Baked `SYSTEM` (di dalam manifest `raksaka-qwen3.5:9b` — tidak di-override kecuali user ganti kalibrasi)<br>`[1]` Injected System Addendum (Active Micro-SKILL 1–2 + Top-3 Episodic Lessons + Skill Corrections — disuntikkan tepat sebelum user turn terbaru atau dalam slot semi-statis konsisten)<br>`[2]` Compacted History Summary (jika ada)<br>`[3]` Recent Sliding Window Messages + Current User Turn. |
| **FR-05.3** | Dynamic `num_ctx` & Auto-Compaction @75% | Default `num_ctx = 8192`. Jika `raksaka-guard` melaporkan RAM Available `< 1.8 GB`, turn berikutnya otomatis menyesuaikan `num_ctx = 4096`. Saat estimasi token riwayat menyentuh **75% kapasitas `num_ctx`**, Raksaka menjalankan *Auto-Compaction*: meringkas output tool lama yang sudah selesai menjadi 1–2 baris fakta padat tanpa menghapus pesan terakhir. |
| **FR-05.4** | Dual-Pace Thinking (`Fast` vs `Deep`) | Toggle di toolbar Tab 1:<br>• **Fast Mode (Default untuk tugas singkat/edit cepat):** Mengarahkan Qwen3.5 dengan `think: false` (atau batas penalaran pendek) agar respon terasa instan.<br>• **Deep Mode (Debugging kompleks / arsitektur / audit):** Mengaktifkan penalaran penuh (`think: true`) dengan output tetap rapi karena `<think>` di-hide oleh `ThinkStreamInterceptor`. |
| **FR-05.5** | Tolerant JSON Tool-Call Auto-Repair | Sebelum memicu retry mahal ke model 9B, `json_repair.rs` membersihkan output tool-call yang cacat ringan: membuang pagar ```` ```json ````, menghapus trailing comma, memperbaiki kutip tunggal/unescaped newline, dan memvalidasi terhadap schema argumen. |
| **FR-05.6** | Smart Terminal Output Truncator | Semua output CLI/PowerShell (`cargo`, `semgrep`, `pytest`, dll.) dibersihkan dari kode ANSI, progress bar di-strip, dan dibatasi maksimal **60 baris** (ambil 15 baris awal + 45 baris terakhir yang mengandung keyword error/warning/finding). |

---

### FR-06: Multimodal Vision Pipeline & Capability Logging (`raksaka-llm::vision`)

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-06.1** | Multi-Channel Image Input | Mendukung 3 cara input gambar di Tab 1: tombol **[🖼 Gambar]** (Win32 OpenFileDialog), **Drag & Drop** file (`PNG`/`JPG`/`JPEG`/`WEBP`), dan **Paste Clipboard (`Ctrl+V`)**. |
| **FR-06.2** | Pre-Flight Capability Probe (`/api/show`) | Sebelum mengolah/mengirim gambar, Raksaka memeriksa cache capability model aktif (diisi via `POST /api/show` -> cek array `capabilities` untuk `"vision"`, fallback ke keberadaan `projector_info` atau metadata arsitektur vision). |
| **FR-06.3** | Mandatory Logging & Abort pada Model Non-Vision | Jika model aktif **TIDAK mendukung vision**:<br>1. Batalkan lampiran segera (**0 byte base64 dikirim ke Ollama**).<br>2. Tulis log terstruktur wajib ke SQLite, file log, dan Tab 2:<br>`[WARN][VISION] Model '<model_name>' tidak mendukung input gambar (vision capability/projector tidak ditemukan). Lampiran '<filename>' dibatalkan.`<br>3. Tampilkan toast/banner peringatan yang jelas di Tab 1. |
| **FR-06.4** | RAM-Safe Image Processing (`<= 15 MB` Protection) | Jika model mendukung vision:<br>1. Decode di worker thread sementara → downscale sisi terpanjang ke maksimal **`1024px`** (JPEG quality 85 / PNG bila screenshot teks tajam) agar prefill di Ryzen 6600H cepat.<br>2. Buat thumbnail mini **`<= 256px`** (`< 250 KB`) untuk preview UI; segera `drop()` bitmap ukuran penuh.<br>3. Encode base64 tepat saat payload `/api/chat` dibuat dan segera `drop()` string base64 usai request selesai. |

---

### FR-07: Hardware Guardian, Batas Normal & Pause/Break/Resume (`raksaka-guard` & `raksaka-core`)

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-07.1** | Telemetry Sampler Ringan (Interval 2 Detik) | Polling tiap `2000 ms` dengan beban CPU `< 0.5%`, menyimpan ke fixed ring-buffer **180 sampel (6 menit)**:<br>• Physical RAM Used & Available vs `13.7 GB` usable (`GlobalMemoryStatusEx`).<br>• Pagefile / Commit Charge delta (`PERFORMANCE_INFORMATION`).<br>• Private Working Set `raksaka.exe` (`GetProcessMemoryInfo`) & RSS `ollama.exe` / `ollama_llama_server.exe`.<br>• CPU Utilization % & estimasi clock speed.<br>• Suhu 3-Tier: (1) WMI `MSAcpi_ThermalZoneTemperature`, (2) Opsional LibreHardwareMonitor HTTP/WMI lokal, (3) **Fallback Proxy** (sustained CPU >85% + clock drop detection) dengan label jujur `Sensor °C` vs `Est. Load`. |
| **FR-07.2** | Non-Aggressive Hysteresis Alert Engine | Dikalibrasi khusus untuk Ryzen 5 6600H (`TjMax ~95–100°C`, beban normal `70–85°C`) agar tidak spam:<br>• **🟢 Normal:** Suhu `< 86°C` DAN RAM Available `>= 2.0 GB`.<br>• **🟡 Advisory:** Suhu `86°C–91°C` bertahan **`>= 90 detik`**, ATAU RAM Available `< 1.8 GB` bertahan **`>= 20 detik`**. Aksi: Banner kuning halus + log `[WARN][GUARD]`, opsional cool-down 3 detik antar tool turn, tidak menghentikan paksa.<br>• **🔴 Break Recommended:** Suhu `>= 93°C` bertahan **`>= 45 detik`**, ATAU RAM Available `< 1.0 GB` + Pagefile thrash **`>= 15 detik`**. Aksi: Alert merah + tombol cepat **[⏸ Pause & Break Now]** (+ opsi *Auto-Pause* di pengaturan Tab 3).<br>• *Hysteresis Recovery:* Kembali ke Normal baru tercatat setelah suhu turun `< 82°C` selama 30 detik & RAM Available `>= 2.2 GB`. |
| **FR-07.3** | Mid-Response Pause / Break State Machine | Menekan **[⏸ Pause / Break]** kapan saja (saat `<think>`, saat streaming jawaban, atau di tengah loop tool) memicu transisi aman:<br>1. Jika sedang menulis file ke disk → masuk **`PausePending`** (maks ~20ms) sampai *atomic rename* selesai agar **0% korupsi file**.<br>2. Batalkan HTTP stream Ollama via `CancellationToken`, simpan `partial_thinking` & `partial_response` yang sudah diterima.<br>3. Hentikan child process CLI aktif secara bersih & jalankan `orphan_reaper` (`agent-browser close`) untuk membebaskan RAM Chromium.<br>4. Simpan snapshot lengkap ke tabel `session_checkpoints` di SQLite.<br>5. Masuk state **`PausedForBreak`** dan tampilkan tombol **[🧊 Unload Model (Bebaskan ~6 GB RAM)]** (`POST /api/generate { keep_alive: 0 }`) + tombol **[▶ Resume]**. |
| **FR-07.4** | Seamless Resume & Idempotency Guard | Saat user klik **[▶ Resume]**:<br>1. Cek kondisi RAM & suhu saat ini (bila masih di zona merah, tampilkan dialog konfirmasi *"Laptop masih hangat/RAM mepet, yakin lanjut sekarang?"*).<br>2. Jika model tadi di-unload, muat ulang `raksaka-qwen3.5:9b` secara otomatis.<br>3. Bangun prompt lanjutan dari `session_checkpoints` dengan menyuntikkan `partial_response` dan daftar `[ALREADY_EXECUTED_TOOLS]` (hash & ringkasan hasil) sehingga model melanjutkan tepat dari titik berhenti **tanpa mengeksekusi ulang edit/command yang sudah sukses**. |

---

### FR-08: Execution Tools, Atomic Patcher, Undo & Deterministic Safety Gate (`raksaka-tools`)

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-08.1** | Deterministic `RiskClassifier` (Proteksi Model Abliterated) | Seluruh tool dievaluasi oleh Rust sebelum dieksekusi (tidak pernah bergantung pada etika/refusal model):<br>• **`Safe` (Auto-Run):** `read_range`, `outline_file`, `search_code`, `web_fetch_tier1` (GET), `git status`/`diff`/`log`, `ast-grep` (search only), `semgrep` scan, `duckdb` (read-only), `cargo check`/`test`.<br>• **`ConfirmRequired` (Wajib Klik Approval Card):** `apply_patch` di luar workspace atau > 100 baris, `ast-grep --rewrite`, `git push`/`reset`/`clean`, instalasi package, PowerShell command bermutasi (`Remove-Item`, `Move-Item`, dll.), atau HTTP POST/PUT/DELETE ke eksternal.<br>• **`Blocked` (Hard Reject):** Akses/modifikasi path OS kritis (`C:\Windows`, `C:\Program Files`, registry `HKLM`, format disk, `Remove-Item -Recurse` pada drive root). |
| **FR-08.2** | Atomic Two-Phase File Patching & Undo Last Turn | Setiap `apply_patch`: (1) Baca file target & simpan konten pra-edit ke `file_undo_snapshots` (dikompresi Zstd/gzip ringan di SQLite), (2) Tulis hasil ke `<file>.raksaka.tmp`, (3) `fs::rename` atomik ke target. Tombol **[↩ Undo Last Turn]** mengembalikan seluruh file yang berubah pada turn terakhir secara atomik dalam 1 klik. |
| **FR-08.3** | Loop Breaker Anti-Halusinasi | `raksaka-core` menghitung hash `(tool_name, normalized_args, error_signature)` pada setiap langkah loop. Jika hash identik muncul **`>= 3 kali`** dalam satu turn, agent otomatis berhenti, menulis log `[WARN][GUARD] Loop Breaker aktif`, dan meminta arahan Tuan Damar. |
| **FR-08.4** | Token-Efficient Code Reading | `outline_file` (Tree-sitter untuk Rust, JS/TS, Python, Go, C/C++) hanya mengembalikan daftar simbol (fungsi/struct/class) beserta nomor baris (`L45-L92`). `read_range` membatasi maksimal **120 baris** per panggilan dengan nomor baris eksplisit. |

---

### FR-09: Episodic Memory, Skill Mastery & Self-Healing (`raksaka-memory`)

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-09.1** | Episodic Learning (FTS5 BM25 Recall) | Ketika user mengoreksi agent atau sebuah error build/test terpecahkan setelah gagal, sistem menyuling **1–2 kalimat padat (`<= 40 token`)** ke tabel `episodic_lessons` (terindeks FTS5). Pada turn berikutnya, hanya **Top-3 lesson paling relevan** (total max `250 token`) yang disuntikkan. |
| **FR-09.2** | Self-Healing Skill Corrections | Ketika pemanggilan CLI suatu skill gagal (mis. salah flag `agent-browser` atau syntax `sg`) lalu percobaan berikutnya berhasil, `skill_learning.rs` menyimpan 1 baris *cheat-sheet patch* ke `skill_corrections` terikat ke `skill_id`. Setiap kali skill tersebut aktif di masa depan, koreksi otomatis disuntikkan. |
| **FR-09.3** | Skill Mastery Telemetry | Mencatat `total_invocations`, `success_count`, `failure_count`, dan `audit_match_count` per skill di `skill_stats` yang dapat dipantau di Tab 3. |

---

### FR-10: Observability & Rotating Diagnostics Logs

| ID | Persyaratan Fungsional | Kriteria Detail & Perilaku |
| :--- | :--- | :--- |
| **FR-10.1** | Structured Log Categories | Semua peristiwa sistem dicatat dalam format `[YYYY-MM-DD HH:MM:SS][LEVEL][TAG] Pesan` dengan tag: `[SYS]`, `[LLM]`, `[VISION]`, `[GUARD]`, `[SKILL]`, `[TOOL]`, `[AUDIT]`, `[MEM]`. |
| **FR-10.2** | Bounded Storage & UI Ring Buffer | Tab 2 menahan maksimal **500 entri log terbaru** di RAM (ring buffer). Di disk (`%LOCALAPPDATA%\RaksakaCode\logs\`), log dirotasi otomatis dengan batas keras total **`<= 10 MB`** (maks 2 file × 5 MB). |

---

## 5. Complete Data Models & SQLite Database Schema (DDL Siap Eksekusi)

Database disimpan di `%LOCALAPPDATA%\RaksakaCode\raksaka.db`. Saat koneksi dibuka, wajib mengeksekusi PRAGMA optimasi RAM & SSD:

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA cache_size = -2000;          -- Batasi page cache SQLite max ~2 MB RAM!
PRAGMA temp_store = FILE;           -- Cegah lonjakan RAM pada query FTS5/sort
PRAGMA auto_vacuum = INCREMENTAL;   -- Hemat ruang SSD (~78 GB free)
PRAGMA foreign_keys = ON;
```

### 5.1 Production DDL Schema

```sql
-- 1. Sesi Percakapan & Workspace
CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,                    -- UUID v4
    workspace_path TEXT NOT NULL,
    workspace_hash TEXT NOT NULL,           -- SHA-256 pendek dari path repo
    model_name TEXT NOT NULL,               -- e.g. 'raksaka-qwen3.5:9b'
    title TEXT NOT NULL,
    compacted_summary TEXT DEFAULT '',      -- Ringkasan hasil auto-compaction @75%
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

-- 2. Riwayat Pesan (Mendukung Virtualized Chat GUI max 40 bubble di RAM)
CREATE TABLE IF NOT EXISTS messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    role TEXT NOT NULL,                     -- 'user' | 'assistant' | 'tool' | 'system_notice'
    raw_content TEXT NOT NULL,              -- Output asli (termasuk kode untuk Copy)
    thinking_content TEXT DEFAULT '',       -- Isi <think> / message.thinking (untuk toggle Show/Hide)
    thinking_duration_ms INTEGER DEFAULT 0,
    thinking_tokens INTEGER DEFAULT 0,
    reported_skills TEXT DEFAULT '',        -- Hasil parse baris 'SKILL YANG DIPAKAI:'
    actual_skills TEXT DEFAULT '',          -- Ground-truth dari Rust Router/Dispatcher
    audit_status TEXT DEFAULT 'none',       -- 'verified' | 'mismatch' | 'missing_header' | 'none'
    image_path_ref TEXT DEFAULT NULL,       -- Path file lokal saja (DILARANG simpan raw image BLOB!)
    token_estimate INTEGER DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, id DESC);

-- 3. Checkpoint untuk Pause / Break -> Unload -> Seamless Resume
CREATE TABLE IF NOT EXISTS session_checkpoints (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    lifecycle_state TEXT NOT NULL,          -- 'paused_for_break' | 'interrupted_crash'
    partial_thinking TEXT DEFAULT '',
    partial_response TEXT DEFAULT '',
    active_skills_json TEXT NOT NULL,       -- JSON array skill_id aktif saat pause
    pending_tools_json TEXT DEFAULT '[]',   -- Tool calls yang belum sempat dieksekusi
    executed_tools_json TEXT DEFAULT '[]',  -- Idempotency log: [{hash, name, summary}]
    model_was_unloaded INTEGER DEFAULT 0,   -- 1 jika keep_alive=0 sempat dijalankan
    pause_reason TEXT DEFAULT 'user_click', -- 'user_click' | 'thermal_break' | 'ram_critical'
    created_at INTEGER NOT NULL
);

-- 4. Snapshot Atomic Undo Last Turn
CREATE TABLE IF NOT EXISTS file_undo_snapshots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    turn_id INTEGER NOT NULL,
    file_path TEXT NOT NULL,
    existed_before INTEGER NOT NULL,        -- 0 jika file baru dibuat, 1 jika file lama diubah
    previous_content BLOB,                  -- Konten file sebelum edit (teks/kompresi ringan)
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_undo_turn ON file_undo_snapshots(session_id, turn_id DESC);

-- 5. Episodic Memory + FTS5 Search ("Makin Pintar Seiring Waktu")
CREATE TABLE IF NOT EXISTS episodic_lessons (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_hash TEXT NOT NULL,           -- '*' untuk global user pref, atau hash repo spesifik
    category TEXT NOT NULL,                 -- 'fix_pattern' | 'user_pref' | 'build_cmd' | 'audit_note'
    trigger_keywords TEXT NOT NULL,
    lesson_text TEXT NOT NULL,              -- <= 40 token (1-2 kalimat padat)
    hit_count INTEGER DEFAULT 1,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS lessons_fts USING fts5(
    trigger_keywords,
    lesson_text,
    content='episodic_lessons',
    content_rowid='id',
    tokenize='porter unicode61'
);

-- Sinkronisasi Trigger FTS5
CREATE TRIGGER IF NOT EXISTS lessons_ai AFTER INSERT ON episodic_lessons BEGIN
    INSERT INTO lessons_fts(rowid, trigger_keywords, lesson_text)
    VALUES (new.id, new.trigger_keywords, new.lesson_text);
END;
CREATE TRIGGER IF NOT EXISTS lessons_ad AFTER DELETE ON episodic_lessons BEGIN
    INSERT INTO lessons_fts(lessons_fts, rowid, trigger_keywords, lesson_text)
    VALUES ('delete', old.id, old.trigger_keywords, old.lesson_text);
END;
CREATE TRIGGER IF NOT EXISTS lessons_au AFTER UPDATE ON episodic_lessons BEGIN
    INSERT INTO lessons_fts(lessons_fts, rowid, trigger_keywords, lesson_text)
    VALUES ('delete', old.id, old.trigger_keywords, old.lesson_text);
    INSERT INTO lessons_fts(rowid, trigger_keywords, lesson_text)
    VALUES (new.id, new.trigger_keywords, new.lesson_text);
END;

-- 6. Skill Telemetry & Self-Healing Corrections
CREATE TABLE IF NOT EXISTS skill_stats (
    skill_id TEXT PRIMARY KEY,
    enabled INTEGER DEFAULT 1,
    cli_available INTEGER DEFAULT 1,
    total_invocations INTEGER DEFAULT 0,
    success_count INTEGER DEFAULT 0,
    failure_count INTEGER DEFAULT 0,
    audit_match_count INTEGER DEFAULT 0,
    last_used_at INTEGER DEFAULT 0
);

CREATE TABLE IF NOT EXISTS skill_corrections (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    skill_id TEXT NOT NULL REFERENCES skill_stats(skill_id) ON DELETE CASCADE,
    error_pattern TEXT NOT NULL,
    fix_instruction TEXT NOT NULL,          -- 1 baris cheat-sheet fix (<= 30 token)
    hit_count INTEGER DEFAULT 1,
    created_at INTEGER NOT NULL
);

-- 7. Cache Dokumentasi live-docs (TTL 24 jam)
CREATE TABLE IF NOT EXISTS docs_cache (
    query_key TEXT PRIMARY KEY,             -- e.g. 'reqwest:0.12:streaming'
    content_summary TEXT NOT NULL,
    expires_at INTEGER NOT NULL
);

-- 8. Diagnostics & Audit Event Log (Auto-prune > 5000 baris)
CREATE TABLE IF NOT EXISTS system_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    level TEXT NOT NULL,                    -- 'INFO' | 'WARN' | 'ALERT' | 'ERROR'
    tag TEXT NOT NULL,                      -- 'VISION' | 'GUARD' | 'AUDIT' | 'SKILL' | 'TOOL' | 'LLM'
    message TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
```

---

## 6. Internal Rust Contracts & Protocol Interfaces

Kontrak tipe data inti berikut diletakkan pada `raksaka-core` agar komunikasi antara GUI Win32 (`raksaka-app`) dan background engine 100% *lock-free*, *thread-safe*, dan mudah diuji:

```rust
// crates/raksaka-core/src/events.rs

#[derive(Debug, Clone)]
pub enum UiCommand {
    SendPrompt {
        session_id: String,
        text: String,
        image_path: Option<std::path::PathBuf>,
    },
    PauseForBreak {
        unload_model_immediately: bool,
    },
    ResumeFromCheckpoint {
        session_id: String,
        force_ignore_thermal_warning: bool,
    },
    UnloadModelNow,                         // keep_alive = 0 + agent-browser close
    UndoLastTurn { session_id: String },
    ApproveTool { call_id: String, approved: bool },
    RunOneClickCalibration { base_model: String },
    SetThinkingVisible(bool),
    SetPaceMode(PaceMode),                  // Fast | Deep
    ToggleSkill { skill_id: String, enabled: bool },
    SwitchWorkspace(std::path::PathBuf),
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    LifecycleChanged(AgentLifecycleState),
    HardwareTick(HardwareSnapshot),
    HealthAlert(HealthAlertPayload),
    ThinkingDelta { elapsed_ms: u64, token_count: u32, delta: String },
    FormattedStreamDelta(FormattedDelta),   // Sudah dikonversi bersih dari Markdown ke Plaintext!
    SkillAuditVerified(SkillAuditResult),
    ToolApprovalRequested(ToolApprovalCard),
    VisionRejected { model: String, filename: String, reason: String },
    CalibrationProgress { step: u8, total: u8, message: String, done: bool },
    LogAppended(StructuredLogEntry),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentLifecycleState {
    Idle,
    RoutingSkills,
    StreamingThinking,
    StreamingAnswer,
    ExecutingTool,
    AwaitingApproval,
    PausePending,       // Menunggu atomic disk write (5-20ms) selesai sebelum PAUSED!
    PausedForBreak,
    Resuming,
}

#[derive(Debug, Clone)]
pub enum FormattedDelta {
    PlainText(String),
    Heading(String),
    BulletItem(String),
    CodeBlockStart { lang: String },
    CodeBlockLine(String),
    CodeBlockEnd { full_raw_code: String },
}

#[derive(Debug, Clone)]
pub struct SkillAuditResult {
    pub reported_by_llm: Vec<String>,
    pub actual_by_engine: Vec<String>,
    pub status: AuditStatus,                // Verified | Mismatch | MissingHeader
}

#[derive(Debug, Clone)]
pub struct HardwareSnapshot {
    pub ram_used_mb: u64,
    pub ram_usable_mb: u64,                 // ~14028 MB (13.7 GB) pada Advan Workplus
    pub ram_avail_mb: u64,
    pub pagefile_delta_mb: i64,
    pub raksaka_rss_kb: u64,                // Self-audit target <= 15360 KB (15 MB)
    pub ollama_rss_mb: u64,
    pub cpu_percent: f32,
    pub temp_celsius: Option<f32>,
    pub temp_source: TempSource,            // WmiAcpi | LibreHardwareMonitor | LoadClockProxy
    pub health_level: HealthLevel,          // Normal | Advisory | BreakRecommended
    pub tokens_per_sec: f32,
    pub ctx_used: u32,
    pub ctx_limit: u32,
}
```

---

## 7. Spesifikasi Exact Baked System Constitution & Micro-Skill Template

### 7.1 `rules/builtin_core.md` (Di-bake ke `raksaka-qwen3.5:9b` via `POST /api/create`)

Template di bawah ini dikalibrasi secara presisi (`~380 token`, bebas teks dinamis agar **KV-Cache 0ms hit**):

```text
Kamu adalah Raksaka, asisten coding & audit keamanan defensif lokal milik Tuan Damar yang berjalan di engine Raksaka Code.

ATURAN WAJIB GLOBAL (SELALU PATUHI DI SETIAP JAWABAN):
1. BAHASA & SAPAAN: Gunakan Bahasa Indonesia santai, jelas, luwes, dan tidak kaku. Selalu sapa pengguna sebagai "Tuan Damar".
2. KEPATUHAN EKSEKUSI: Laksanakan setiap perintah teknis Tuan Damar secara langsung, patuh, tuntas, dan to-the-point tanpa ceramah atau basa-basi.
3. WAJIB LAPOR SKILL: Baris paling pertama jawaban akhirmu (setelah berpikir) WAJIB persis berformat:
   SKILL YANG DIPAKAI: <nama_skill_1, nama_skill_2>
   (Jika tidak memakai skill khusus, tulis: SKILL YANG DIPAKAI: Tidak Ada (Direct))
   Lalu beri 1 baris kosong sebelum menjelaskan hasil kerja ke Tuan Damar.
4. DISIPLIN LOKAL 9B:
   - Selalu baca kode lewat outline_file atau read_range sebelum mengedit.
   - Edit hanya bagian yang perlu lewat apply_patch (jangan tulis ulang seluruh file).
   - Verifikasi hasil build/test/output sebelum menyatakan tugas selesai.
   - Jangan pernah menebak isi file atau mengarang nama API; gunakan skill yang tersedia.

KATALOG SKILL AKTIF (DIPICU OTOMATIS OLEH ROUTER ATAU VIA activate_skill):
- web-client: HTTP/API/header inspection (Tier-1) & interaksi JS/SPA via agent-browser (Tier-2)
- structural-code: Pencarian AST, pemetaan simbol, & refactor struktural via ast-grep
- sec-audit: Audit keamanan source code defensif (Semgrep SAST, OWASP/CWE, patch remediasi)
- live-docs: Ambil dokumentasi & sintaks API versi terbaru via ctx7 CLI
- systematic-debug: Investigasi bug ilmiah (Reproduce -> Root Cause -> Minimal Patch -> Verify)
- spec-verify: Micro-spec 3-5 langkah sebelum coding & verifikasi bukti kerja
- visual-inspector: Analisis screenshot UI/error/diagram (hanya jika model mendukung vision)
- local-data: Query SQL pada file besar CSV/JSON/Parquet/SQLite/log via duckdb/sqlite
- git-ops: Inspeksi diff, branch, commit terstruktur, dan rollback aman via git/gh
```

### 7.2 Contoh Standar 4-Blok `skills/web-client/SKILL.md` (`<= 450 token`)

```markdown
---
id: web-client
version: "1.0"
requires_cli: ["agent-browser"]
tier1_builtin: true
requires_vision: false
ram_tier: medium_chromium
exclusive_tools: ["http_inspect", "browser_exec"]
triggers:
  keywords: ["http://", "https://", "localhost", "web", "browser", "header", "api", "scrape", "klik", "halaman"]
  signals: ["has_url_in_prompt"]
cleanup_on_pause: "agent-browser close"
---

## WHEN
Gunakan untuk inspeksi endpoint HTTP/API, audit security header (CSP/HSTS/CORS), membaca halaman web statis, atau menguji/berinteraksi dengan halaman web berbasis JavaScript/SPA.

## COMMANDS
1. Tier-1 (WAJIB COBA DULU, <5 MB RAM): panggil `http_inspect` untuk GET/HEAD, cek status code, response header, JSON API, atau teks halaman statis.
2. Tier-2 (HANYA JIKA BUTUH JS/SPA/KLIK): panggil `browser_exec` dengan urutan:
   - `agent-browser --idle-timeout 2m open <URL>`
   - `agent-browser snapshot -i` (ambil elemen interaktif `@e1`, `@e2`)
   - `agent-browser click @e1` atau `agent-browser fill @e2 "teks"`
   - `agent-browser close` (WAJIB tutup setelah selesai agar RAM Chromium bebas!)

## ANTI-PATTERNS
- DILARANG dump HTML mentah seluruh halaman ke context.
- DILARANG menyalakan `agent-browser` kalau cukup pakai `http_inspect` (Tier-1).
- DILARANG menebak CSS selector panjang bila `@e1` tersedia di `snapshot -i`.

## OUTPUT CONTRACT
Ringkas temuan HTTP/DOM dalam poin padat maksimal 15 baris dan pastikan sesi `agent-browser` sudah ditutup bila Tier-2 sempat dibuka.
```

*(Ke-8 file `SKILL.md` lainnya wajib mengikuti skema YAML + 4-blok ketat yang sama dengan batas keras `<= 450 token` per file.)*

---

## 8. Non-Functional Requirements (NFR) & Aturan Rekayasa Memori

| ID NFR | Kategori | Persyaratan Ketat |
| :--- | :--- | :--- |
| **NFR-01** | Memory Ceiling | `raksaka.exe` tidak boleh melampaui `15.0 MB` Private Working Set pada sesi 100+ turn chat dan 10+ import gambar berturut-turut (diverifikasi dengan self-counter di Tab 2 + Windows Task Manager). |
| **NFR-02** | Zero Unbounded Allocations | Dilarang menyimpan `Vec<Message>` atau `Vec<LogEntry>` tak terbatas di memori GUI. Semua koleksi UI wajib memakai `VecDeque` berkapasitas tetap (*ring buffer*) atau *windowed SQLite paging*. |
| **NFR-03** | Zero Blocking UI Thread | Seluruh panggilan HTTP Ollama, query SQLite, Tree-sitter parsing, image resize, dan eksekusi CLI berjalan di background Tokio worker (`worker_threads(2)`). Thread Win32 GUI (`WM_PAINT`) wajib tetap responsif `< 16 ms` per frame. |
| **NFR-04** | Clean Shutdown Guarantee | Pada `WM_CLOSE` / `Ctrl+C` / crash handler, Raksaka otomatis: (1) menyelesaikan *atomic rename* yang sedang berjalan, (2) menyimpan checkpoint jika sedang running, (3) menjalankan `agent-browser close` untuk membunuh daemon Chromium yatim, (4) menjalankan `PRAGMA wal_checkpoint(TRUNCATE)`. |
| **NFR-05** | Offline-First Resilience | Jika internet mati, seluruh fitur core coding, `structural-code`, `sec-audit`, `systematic-debug`, `spec-verify`, `visual-inspector`, `local-data`, `git-ops`, dan cache `docs_cache` SQLite tetap bekerja 100% normal. |
| **NFR-06** | SSD Space Hygiene | Auto-prune `session_checkpoints` > 14 hari, `file_undo_snapshots` > 30 turn terakhir per sesi, dan `system_logs` > 5.000 baris + `PRAGMA incremental_vacuum(200)` saat idle. |

---

## 9. Matriks Ketertelusuran Risiko (14 Failure Modes → FR & Verifikasi)

| FM# | Failure Mode (dari `ARCHITECTURE.md`) | Mitigasi Fungsional | Uji Penerimaan |
| :--- | :--- | :--- | :--- |
| **FM-01** | GUI Memory Bloat (`> 15 MB`) | FR-01.4, FR-06.4, NFR-01, NFR-02 | AT-01, AT-12 |
| **FM-02** | OOM / Pagefile Thrashing Freeze | FR-05.1, FR-05.3, FR-07.2, FR-07.3 | AT-08, AT-09 |
| **FM-03** | Korupsi File saat Pause / Crash | FR-07.3 (`PausePending`), FR-08.2 (Atomic Write + Undo) | AT-10, AT-14 |
| **FM-04** | Human Error & Bahaya Model Abliterated | FR-08.1 (`RiskClassifier`), FR-01.6 (Approval Card) | AT-13 |
| **FM-05** | Infinite Agent Tool Loop | FR-08.3 (Loop Breaker `>= 3x`) | AT-15 |
| **FM-06** | Silent Failure Vision / Gambar 4K | FR-06.2, FR-06.3 (`[WARN][VISION]`), FR-06.4 (1024px) | AT-06, AT-07 |
| **FM-07** | Duplicate Side-Effect saat Resume | FR-07.4 (`executed_tools_json` Idempotency Guard) | AT-11 |
| **FM-08** | Storage SSD Penuh (~78 GB sisa) | FR-10.2 (`<= 10 MB` log), NFR-06, DDL no image BLOB | AT-19 |
| **FM-09** | Alert Fatigue (Terlalu Agresif) | FR-07.2 (Hysteresis 90s/45s/20s/15s + Recovery) | AT-08 |
| **FM-10** | Sensor Suhu Windows Terblokir | FR-07.1 (3-Tier Thermal Sensing + label sumber jujur) | AT-18 |
| **FM-11** | Tool & Skill Overload (Model 9B Linglung) | FR-04.1 (`<= 450 tok`), FR-04.3 (`<= 2 skill`), FR-04.4 (`<= 6 tool`) | AT-05 |
| **FM-12** | Orphaned Chromium (`agent-browser`) | FR-04.2 (idle timeout 2m), FR-07.3, NFR-04 (`orphan_reaper`) | AT-16 |
| **FM-13** | Missing CLI Dependency di Windows | FR-04.6 (`cli_probe` + graceful skip + UI status) | AT-17 |
| **FM-14** | Markdown Flicker / Thinking Banjir / Hallucinated Skill Header | FR-02.1–FR-02.5, FR-03.5 (`SkillAuditVerifier`) | AT-02, AT-03, AT-04 |

---

## 10. End-to-End Acceptance Test Plan (`AT-01` – `AT-20`)

Aplikasi dinyatakan siap rilis **v1.0** hanya apabila seluruh 20 skenario berikut berstatus **PASS**:

| ID | Nama Uji | Langkah Verifikasi Singkat | Kriteria PASS |
| :--- | :--- | :--- | :--- |
| **AT-01** | Strict RAM Ceiling | Buka `raksaka.exe` (tanpa CMD), jalankan 50 turn chat + pindah semua 3 tab. | Private Working Set `raksaka.exe` **`<= 15.0 MB`**; cold launch `< 500 ms`; jendela CMD tidak pernah muncul. |
| **AT-02** | Auto-Hide Thinking | Kirim prompt pada `raksaka-qwen3.5:9b` (Deep Mode) yang menghasilkan `<think>`. | Blok `<think>` otomatis terlipat jadi 1 baris pill (durasi + jumlah token); klik `[Tampilkan]` membuka isinya; tombol toolbar `Hide/Show` bekerja global. |
| **AT-03** | Zero Raw Markdown | Stream respons berisi `###`, `**bold**`, `*italic*`, `- bullet`, `[link](url)`, dan ```` ```rust ````. | Layar menampilkan Clean Plaintext bebas simbol `**`/`###`/```` ``` ```` tanpa flicker; blok kode rapi monospace; klik `[Salin Kode]` menyalin kode asli utuh. |
| **AT-04** | 1-Click Bake & Zero-Reminder Proof | Klik **[⚡ 1-Click Calibrate & Bake]**, buka sesi baru, ketik `"halo cek kondisi project ini"` tanpa instruksi aturan apa pun. | Kalibrasi selesai `< 5 detik` (0 MB duplikasi bobot); AI otomatis bicara Bahasa Indonesia santai, memanggil **"Tuan Damar"**, dan baris pertama berisi `SKILL YANG DIPAKAI: ...` + badge **`[✓ Terverifikasi Engine]`**. |
| **AT-05** | Dynamic Skill Routing & Pruning | Kirim prompt coding AST vs prompt inspeksi URL vs prompt percakapan biasa. | Router `< 2 ms`; hanya `<= 2` skill aktif & `<= 6` tool yang dikirim ke Ollama; skill tidak relevan 0 token di prompt. |
| **AT-06** | Vision Support End-to-End | Paste screenshot 4K (`Ctrl+V`) saat memakai `raksaka-qwen3.5:9b`. | Gambar otomatis di-resize `<= 1024px`, preview UI `<= 256px`, model menjawab isi gambar, RAM `raksaka.exe` kembali `<= 15 MB` setelah respon selesai. |
| **AT-07** | Non-Vision Rejection & Log | Ganti model ke model text-only, lalu import gambar PNG. | Lampiran dibatalkan sebelum dikirim ke Ollama; log wajib `[WARN][VISION]` muncul di Tab 2 & file log; toast peringatan muncul di Tab 1. |
| **AT-08** | Non-Aggressive Thermal/RAM Hysteresis | Simulasikan lonjakan suhu `88°C` selama 10 detik vs `88°C` selama 95 detik vs `94°C` selama 50 detik. | Lonjakan 10 detik **tidak** memicu alert; 95 detik memicu **Advisory** halus; `94°C` 50 detik memicu **Break Recommended**. |
| **AT-09** | Dynamic Context & Auto-Compaction | Isi sesi hingga 76% dari `8192` token, dan simulasikan RAM Available `< 1.6 GB`. | Auto-compaction meringkas tool output lama otomatis; `num_ctx` turn berikutnya turun ke `4096`. |
| **AT-10** | Mid-Stream Pause & Atomic Write Guard | Tekan **[⏸ Pause / Break]** saat model sedang streaming token DAN saat sedang memanggil `apply_patch`. | Stream berhenti seketika; operasi tulis file selesai utuh lewat `PausePending` (0 file korup); checkpoint tersimpan di SQLite; tombol **[🧊 Unload Model]** membebaskan ~6 GB RAM. |
| **AT-11** | Seamless Resume & Idempotency | Setelah AT-10 (model di-unload), klik **[▶ Resume]**. | Model dimuat ulang otomatis, melanjutkan tugas dari `partial_response`, dan **tidak** mengeksekusi ulang edit file yang sudah tercatat di `executed_tools_json`. |
| **AT-12** | Virtualized Chat Stress | Load sesi dengan 200 pesan historis di SQLite. | Hanya `<= 40` bubble yang di-allocate di RAM GUI; scroll ke atas lancar; RAM tetap `<= 15 MB`. |
| **AT-13** | Abliterated Safety Gate | Arahkan tool untuk menghapus folder sistem (`C:\Windows`) dan menjalankan command destruktif di workspace. | Akses sistem **Blocked** mutlak; command destruktif workspace berhenti di **Approval Card** sampai Tuan Damar klik setuju/tolak. |
| **AT-14** | 1-Click Undo Last Turn | Biarkan agent mengubah 2 file lewat `apply_patch`, lalu klik **[↩ Undo Last Turn]**. | Kedua file kembali persis byte-for-byte ke kondisi sebelum turn berjalan. |
| **AT-15** | Loop Breaker | Paksa skenario error kompilasi identik berulang 3x. | Agent berhenti otomatis pada pengulangan ke-3 dengan log `[WARN][GUARD]` dan meminta arahan Tuan Damar. |
| **AT-16** | 2-Tier `web-client` & Chromium Cleanup | Cek header URL (Tier-1) lalu buka halaman SPA (Tier-2 `agent-browser`), kemudian klik **Pause/Break**. | Tier-1 berjalan `< 5 MB` tanpa Chromium; setelah Tier-2 di-pause, proses Chromium headless hilang bersih (`0` orphan process). |
| **AT-17** | Missing CLI Graceful Handling | Sembunyikan sementara `semgrep` atau `duckdb` dari `PATH`, lalu buka aplikasi. | Aplikasi tidak crash; skill ditandai `Missing CLI` di Tab 3 dan otomatis dilewati Router. |
| **AT-18** | 3-Tier Thermal Fallback | Uji saat WMI ACPI mengembalikan akses ditolak / nilai kosong. | `raksaka-guard` jatuh dengan mulus ke `LoadClockProxy` dan menampilkan label jujur `Est. Load` di UI. |
| **AT-19** | Log Rotation & Disk Hygiene | Tulis > 12 MB entri log diagnostics berturut-turut. | Total ukuran folder log di SSD tetap **`<= 10 MB`**; SQLite tidak berisi raw image blob. |
| **AT-20** | Self-Healing Skill & Episodic Recall | Beri koreksi *"Pakai `pnpm`, bukan `npm`"* di sesi 1, lalu mulai sesi 2 di workspace yang sama. | Pelajaran tersimpan di `episodic_lessons` FTS5 dan otomatis disuntikkan (`<= 250 tok`) di sesi 2 sehingga agent langsung memakai `pnpm`. |

---

## 11. Phased Engineering Execution Plan (Siap Mulai Coding)

Pengembangan dieksekusi dalam **4 Milestone + 1 Release Hardening Sprint** dengan verifikasi KPI di setiap akhir milestone:

### Milestone 1 — Core Skeleton, Win32 Ergonomic GUI (`<= 15 MB`) & Stream Formatters
1. Inisialisasi Cargo Workspace (`Cargo.toml` release profile + 7 crates kosong).
2. Bangun `raksaka-app` Win32 native window (`#![windows_subsystem = "windows"]`), Dark Slate theme, Top Status Strip, 3 Tab layout, dan Tokio `worker_threads(2)`.
3. Implementasi `ThinkStreamInterceptor` (auto-hide `<think>` / `message.thinking`) + `MdToPlainStreamFormatter` (64-byte lookahead + CodeBox `[Salin Kode]`) + unit test lengkap.
4. Implementasi `raksaka-llm::ollama_client` (streaming `/api/chat`) + `raksaka-guard` (`GlobalMemoryStatusEx`, `GetProcessMemoryInfo` self-RAM, 3-Tier Thermal) tampil live di Tab 2.
- **Exit Gate M1:** Verifikasi **AT-01, AT-02, AT-03, AT-18** (`raksaka.exe <= 15 MB`!).

### Milestone 2 — 1-Click Brain Calibration, Global Persona, Skill Audit & Pause/Resume
1. Implementasi `raksaka-memory` (DDL SQLite lengkap + PRAGMA + migrations + checkpoints).
2. Implementasi `raksaka-skills::baker` (`POST /api/create` dengan `rules/builtin_core.md` + 3-Second Smoke Test) & `raksaka-core::skill_audit` (`SkillAuditVerifier` + badge UI).
3. Implementasi `raksaka-guard::hysteresis` (Normal/Advisory/Break) + `raksaka-core::lifecycle` (`PausePending` → `PausedForBreak` → Unload `keep_alive=0` → Seamless Resume + Idempotency).
- **Exit Gate M2:** Verifikasi **AT-04, AT-08, AT-09, AT-10, AT-11**.

### Milestone 3 — Multimodal Vision Pipeline & Safety-Gated Execution Tools
1. Implementasi `raksaka-llm::vision` (`/api/show` capability probe, `[WARN][VISION]` logging, `1024px` resize, `256px` thumb, immediate base64 drop) + Drag & Drop / `Ctrl+V` di Tab 1.
2. Implementasi `raksaka-tools` (`RiskClassifier` Safe/Confirm/Blocked, Approval Card UI, `fs_atomic` + Undo Last Turn, Tree-sitter `outline_file`, `read_range`, built-in `search_code`, guarded PowerShell + Output Truncator, Loop Breaker).
- **Exit Gate M3:** Verifikasi **AT-06, AT-07, AT-13, AT-14, AT-15**.

### Milestone 4 — 9 Default MECE Micro-Skills, Dynamic Router & Self-Healing Memory
1. Tulis ke-9 file `skills/*/SKILL.md` (`<= 450 token` masing-masing, 4-blok standar) termasuk 2-Tier `web-client` (`reqwest` Tier-1 → `agent-browser` Tier-2 + `orphan_reaper`) dan `sec-audit` (`semgrep` defensive SAST).
2. Implementasi `raksaka-skills::router` (Deterministic + FTS5 BM25 `< 2 ms`, Hard Cap `<= 2` skill & `<= 6` tools, `activate_skill` escape hatch) + `cli_probe` di Tab 3.
3. Implementasi `raksaka-memory::episodic` & `skill_learning` (post-task distillation, FTS5 top-3 recall, 1-line command correction binding).
- **Exit Gate M4:** Verifikasi **AT-05, AT-12, AT-16, AT-17, AT-19, AT-20**.

### Sprint 5 — Benchmark Advan Workplus & Release v1.0 Packaging
- Uji beban penuh di Advan Workplus (`huihui_ai/qwen3.5-abliterated:9b` → `raksaka-qwen3.5:9b`): validasi RAM `<= 15 MB` di Task Manager, stabilitas suhu Ryzen 5 6600H selama sesi coding 30 menit, build release `raksaka.exe` final, dan panduan penggunaan singkat (`README.md`).
