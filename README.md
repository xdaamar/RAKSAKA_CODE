<p align="center">
  <img src="assets/header.jpg" alt="Raksaka Code Banner" width="100%" />
</p>

<h1 align="center">Raksaka Code (<code>raksaka.exe</code>)</h1>

<p align="center">
  <strong>Local-First, Hardware-Aware AI Coding &amp; Defensive Security Auditing Desktop Agent for Windows 11</strong><br/>
  Pure Rust + Native Win32 GUI (<code>&lt;= 15 MB</code> RAM, Zero-CMD Launch) &bull; Optimized for Local 9B LLMs via Ollama
</p>

<p align="center">
  <a href="https://github.com/xdaamar/RAKSAKA_CODE.git">Repository</a> &bull;
  <a href="PRD.md">PRD v1.0</a> &bull;
  <a href="ARCHITECTURE.md">Architecture Blueprint</a>
</p>

---

## Overview

**Raksaka Code** is a native Windows 11 (x64) desktop coding and defensive security auditing agent engineered from the ground up for resource-constrained laptops (16 GB RAM, `13.7 GB` usable) running local 9B models (`huihui_ai/qwen3.5-abliterated:9b` calibrated to `raksaka-qwen3.5:9b`).

Unlike Electron/Tauri/WebView2 wrappers that consume 100–300+ MB of RAM, `raksaka.exe` uses a pure Win32 native GUI (`windows-rs` + GDI/DirectWrite) with a strict **`<= 15 MB` Private Working Set** memory ceiling, leaving maximum memory for Ollama KV-cache.

### Key Features

- **Ultra-Light Native Win32 GUI (`<= 15 MB` RAM):** Zero-CMD double-click launch, Dark Slate ergonomic theme, 3-Tab layout (`Workspace`, `Monitor & Logs`, `Rules & Skills`), and virtualized chat viewport (max 40 bubbles in RAM).
- **Hideable Thinking & Clean Plaintext Streaming:** `ThinkStreamInterceptor` collapses `<think>` / `message.thinking` into a single summary pill by default; `MdToPlainStreamFormatter` (64-byte lookahead) converts raw Markdown into clean plaintext with isolated monospace code boxes and 1-click copy.
- **1-Click Brain Calibration (`POST /api/create`):** Bakes `rules/builtin_core.md` into `raksaka-qwen3.5:9b` with `0 MB` disk weight duplication and `0ms` KV-cached `Index-0` prefix, enforced by `SkillAuditVerifier`.
- **Dynamic Rust Skill Router (`< 2 ms`):** Hybrid deterministic + SQLite FTS5 BM25 router enforcing a hard cap of **`<= 2` active skills** and **`<= 6` tools** per turn to prevent 9B attention dilution.
- **Non-Aggressive Hardware Guardian:** 3-tier thermal sensing (WMI ACPI → LibreHardwareMonitor → Load/Clock proxy) with sustained hysteresis windows, plus **Pause / Break → Unload Model (`keep_alive=0`) → Seamless Resume** with idempotency guards.
- **Deterministic Safety Gate & Atomic Undo:** `RiskClassifier` (`Safe` / `ConfirmRequired` / `Blocked`) protects against destructive commands, paired with two-phase atomic file writes and 1-click **Undo Last Turn**.
- **Multimodal Vision Pipeline:** Pre-flight `/api/show` capability probe, explicit `[WARN][VISION]` rejection on text-only models, `1024px` max resize, and immediate base64 buffer `drop()`.
- **Episodic & Self-Healing Memory:** Embedded SQLite + FTS5 stores distilled lessons (`<= 40` tokens) and per-skill CLI cheat-sheet corrections.

---

## 9 Default MECE Micro-Skills

Each skill in `skills/<id>/SKILL.md` follows a strict 4-block format (`WHEN`, `COMMANDS`, `ANTI-PATTERNS`, `OUTPUT CONTRACT`) capped at `<= 450` tokens:

| # | Skill ID | Engine / CLI | Exclusive Domain |
| :-: | :--- | :--- | :--- |
| 1 | `web-client` | Built-in Rust HTTP (`reqwest`/`xh`) → `agent-browser` | Tier-1 REST/GraphQL/header inspection (`<5 MB`), Tier-2 JS/SPA interaction |
| 2 | `structural-code` | `ast-grep` (`sg`) + Tree-sitter | AST-based code search, symbol outline, and structural multi-file refactor |
| 3 | `sec-audit` | `semgrep` + OWASP Top 10 / CWE | Defensive SAST, taint tracing, IaC review, and remediation patches |
| 4 | `live-docs` | `context7` (`ctx7`) CLI | Up-to-date library/API documentation lookup with 24h SQLite cache |
| 5 | `systematic-debug` | Scientific Debug Protocol | Reproduce → Root Cause → Minimal Patch → Verify + Loop Breaker |
| 6 | `spec-verify` | Micro-Spec Protocol | 3–5 atomic planning steps + mandatory build/test verification proof |
| 7 | `visual-inspector` | Native Vision (`qwen3.5`) | UI screenshot, mockup, and architecture diagram inspection |
| 8 | `local-data` | `duckdb` / `sqlite3` CLI | Read-only SQL queries on CSV, JSON, Parquet, SQLite, and log files |
| 9 | `git-ops` | `git` / `gh` CLI | Diff inspection, structured commits, branching, and safe rollback |

---

## Workspace Architecture

```text
raksaka_code/
├── Cargo.toml                  # Workspace manifest + release optimization profile
├── config/default_config.toml  # Default hardware, Ollama, UI & safety settings
├── rules/builtin_core.md       # Baked Global Constitution (Index-0 KV-cached)
├── skills/<id>/SKILL.md        # 9 MECE Micro-Skills (<= 450 tokens each)
└── crates/
    ├── raksaka-app/            # Win32 GUI binary (#![windows_subsystem = "windows"])
    ├── raksaka-core/           # Orchestrator, lifecycle state machine, skill audit, budgeter
    ├── raksaka-skills/         # 1-Click Baker, Micro-SKILL parser, hybrid BM25 router, CLI probe
    ├── raksaka-llm/            # Ollama client, vision pipeline, JSON repair, env checker
    ├── raksaka-guard/          # RAM/Pagefile/Thermal telemetry, hysteresis, orphan reaper
    ├── raksaka-memory/         # SQLite WAL + FTS5 store, checkpoints, undo snapshots, lessons
    └── raksaka-tools/          # SafetyGate, atomic patcher, Tree-sitter reader, search, shell
```

---

## Build & Usage

### Prerequisites

- **OS:** Windows 11 (x64)
- **Toolchain:** Rust `1.80+` (`cargo`, MSVC target)
- **Local LLM:** [Ollama](https://ollama.com/) running locally with `huihui_ai/qwen3.5-abliterated:9b`
  ```powershell
  ollama pull huihui_ai/qwen3.5-abliterated:9b
  ```
- **Recommended Ollama Environment Variables (16 GB RAM):**
  ```powershell
  setx OLLAMA_FLASH_ATTENTION 1
  setx OLLAMA_KV_CACHE_TYPE q8_0
  setx OLLAMA_MAX_LOADED_MODELS 1
  ```

### Clone & Build

```powershell
git clone https://github.com/xdaamar/RAKSAKA_CODE.git
cd RAKSAKA_CODE

# Check workspace compilation
cargo check --workspace

# Build optimized release binary (target <= 15 MB RAM)
cargo build --release -p raksaka-app
```

The compiled executable will be at `target/release/raksaka-app.exe` (or `raksaka.exe`).

### First-Run Calibration

1. Launch `raksaka.exe` (double-click, no terminal window).
2. Click **[1-Click Calibrate & Bake Brain]** in Tab 1 (or Tab 3) to compile `raksaka-qwen3.5:9b` via Ollama `/api/create` and run the 3-second smoke test.
3. Start coding or auditing your workspace!
