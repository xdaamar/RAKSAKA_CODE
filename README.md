<p align="center">
  <img src="assets/icon.png" width="140" alt="Raksaka Code Crab Logo" /><br/>
  <img src="assets/banner.png" width="420" alt="Raksaka Code" />
</p>

<p align="center">
  <strong>Local-First, Hardware-Aware AI Coding &amp; Defensive Security Auditing Desktop Agent for Windows 11</strong><br/>
  Pure Rust + Native Win32 GUI (<code>~4.1 MB</code> Private RAM, Zero-CMD Launch) &bull; Optimized for Local 9B LLMs via Ollama
</p>

<p align="center">
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-1.98%2B-dea584?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.98+" /></a>
  <a href="https://www.microsoft.com/windows"><img src="https://img.shields.io/badge/Windows_11-Native_Win32-0078D6?style=flat-square&logo=windows11&logoColor=white" alt="Windows 11 Native" /></a>
  <img src="https://img.shields.io/badge/Private_RAM-~4.1_MB-2ea44f?style=flat-square" alt="~4.1 MB Private RAM" />
  <a href="https://ollama.com/"><img src="https://img.shields.io/badge/LLM-Ollama_Local-000000?style=flat-square&logo=ollama&logoColor=white" alt="Ollama Local LLM" /></a>
  <img src="https://img.shields.io/badge/Skills-9_MECE_Embedded-7c3aed?style=flat-square" alt="9 MECE Skills" />
  <img src="https://img.shields.io/badge/CRT-Static_Zero--Deps-0ea5e9?style=flat-square" alt="Static CRT Zero-Deps" />
  <a href="https://github.com/xdaamar/RAKSAKA_CODE"><img src="https://img.shields.io/github/repo-size/xdaamar/RAKSAKA_CODE?style=flat-square&label=Repo" alt="xdaamar/RAKSAKA_CODE" /></a>
</p>

<p align="center">
  <a href="#why-raksaka-code">Why Raksaka?</a> &bull;
  <a href="#key-features">Key Features</a> &bull;
  <a href="#9-default-mece-micro-skills">9 MECE Skills</a> &bull;
  <a href="#quick-start">Quick Start</a> &bull;
  <a href="PRD.md">PRD v1.0</a> &bull;
  <a href="ARCHITECTURE.md">Architecture</a>
</p>

---

## Overview

**Raksaka Code** (`raksaka.exe`) is a native Windows 11 (x64) desktop coding and defensive security auditing agent engineered from the ground up for resource-constrained laptops (e.g., 16 GB RAM / `13.7 GB` usable) running local 9B models (`huihui_ai/qwen3.5-abliterated:9b` calibrated to `raksaka-qwen3.5:9b`).

Instead of wrapping a Chromium browser via Electron, Tauri, or WebView2, `raksaka.exe` compiles to a **single ~5.6 MB standalone executable** with static CRT linking (`+crt-static`) and embedded default skills — consuming **`~4.1 MB` Private RAM** at idle so your laptop's memory stays free for Ollama's KV-cache.

<details>
<summary><strong>GitHub About &amp; Topics/Tags</strong> (click to copy for Repository Settings)</summary>

**Description:**
> Local-first, hardware-aware AI coding & defensive security auditing desktop agent for Windows 11. Pure Rust + Native Win32 GUI (~4.1 MB RAM, static CRT zero-deps) built for local 9B LLMs via Ollama.

**Topics / Tags:**
```text
rust, local-llm, ollama, ai-coding-agent, win32-gui, low-memory, qwen3, multimodal-vision, ast-grep, semgrep, agent-skills, windows-11
```

</details>

---

## Why Raksaka Code?

| Dimension | Heavy Cloud / Electron Agents | Raksaka Code (`raksaka.exe`) |
| :--- | :--- | :--- |
| **UI Runtime** | Electron / Chromium / WebView2 (`150–400+ MB` RAM) | Pure Win32 + GDI/DirectWrite (`~4.1 MB` Private RAM, `<= 15 MB` ceiling) |
| **Distribution** | Installer + VC++ Redistributable + asset folders | Single ~5.6 MB portable `.exe` (`+crt-static`, embedded skills & rules) |
| **LLM Execution** | Cloud API dependency, subscription & telemetry | 100% Local via Ollama (`huihui_ai/qwen3.5-abliterated:9b` → `raksaka-qwen3.5:9b`) |
| **Prompt & Skill Budget** | Bloated `5,000+` token prompts diluting 9B models | Hybrid BM25 router capping `<= 2` MECE skills & `<= 6` tools per turn |
| **Hardware Safety** | Unchecked spawns, OOM/thermal throttling on laptops | Non-aggressive 3-tier thermal/RAM Guardian + Pause / Break / Unload (`keep_alive=0`) |
| **Security & Undo** | Ad-hoc shell execution | Deterministic `SafetyGate` + two-phase atomic writes + 1-click Undo Last Turn |

---

## Key Features

- **1-Click Brain Baking (`POST /api/create`):** Compiles `rules/builtin_core.md` directly into `raksaka-qwen3.5:9b` with `0 MB` disk weight duplication and `0ms` KV-cached `Index-0` prefix, verified by `SkillAuditVerifier`.
- **Hideable Thinking & Clean Plaintext Streaming:** `ThinkStreamInterceptor` collapses `<think>` / `message.thinking` into a toggleable summary pill by default; `MdToPlainStreamFormatter` (64-byte lookahead) converts raw Markdown into clean plaintext with isolated monospace code boxes and 1-click copy.
- **Vision Pipeline + `[WARN][VISION]` Logging:** Pre-flight `/api/show` capability probe rejects text-only models with an explicit `[WARN][VISION]` log, resizes images to `<= 1024px`, and immediately `drop()`s base64 buffers after dispatch.
- **Non-Aggressive Thermal & RAM Guardian:** 3-tier thermal sensing (WMI ACPI → LibreHardwareMonitor → Load/Clock proxy) with sustained hysteresis windows, plus **Pause / Break → Unload Model (`keep_alive=0`) → Seamless Resume** with idempotency guards.
- **9 MECE Skills + Dynamic Router (`< 2 ms`):** Deterministic + SQLite FTS5 BM25 skill router enforcing `<= 2` active skills and `<= 6` tools per turn, with automatic fallback to embedded default skills when running standalone.
- **Clean Offline Guidance:** If Ollama is stopped or the model is not pulled yet, Workspace chat displays clear setup guidance instead of failing silently.

---

## 9 Default MECE Micro-Skills

Each skill in `skills/<id>/SKILL.md` (and embedded inside `raksaka.exe`) follows a strict 4-block format (`WHEN`, `COMMANDS`, `ANTI-PATTERNS`, `OUTPUT CONTRACT`) capped at `<= 450` tokens:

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

## Quick Start

### 1. Prepare Ollama (16 GB RAM Recommended Profile)

Install [Ollama](https://ollama.com/) and pull the base 9B model:

```powershell
ollama pull huihui_ai/qwen3.5-abliterated:9b

# Recommended environment settings for 16 GB RAM laptops
setx OLLAMA_FLASH_ATTENTION 1
setx OLLAMA_KV_CACHE_TYPE q8_0
setx OLLAMA_MAX_LOADED_MODELS 1
```

### 2. Build from Source (or Copy Standalone `raksaka.exe`)

- **OS:** Windows 10 / 11 (x64)
- **Toolchain:** Rust `1.98+` (`cargo`, MSVC target — `.cargo/config.toml` enables `+crt-static`)

```powershell
git clone https://github.com/xdaamar/RAKSAKA_CODE.git
cd RAKSAKA_CODE

# Run full test suite & lints
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Build standalone portable binary (~5.6 MB, zero external DLL/folder deps)
cargo build --release -p raksaka-app
```

The compiled executable is output at `target\release\raksaka.exe` and can be copied anywhere on any Windows 10/11 x64 machine without VC++ Redistributable or external `skills/` folders.

### 3. First-Run Calibration

1. Double-click `raksaka.exe` (launches directly into the Dark Slate Win32 GUI with zero console window).
2. Click **[1-Click Calibrate & Bake Brain]** in Tab 1 (or Tab 3) to compile `raksaka-qwen3.5:9b` via Ollama `/api/create` and run the 3-second smoke test.
3. Open a workspace folder and start coding or auditing.

---

## Project Structure

```text
RAKSAKA_CODE/
├── .cargo/config.toml          # Static CRT (+crt-static) for zero-dep Windows portability
├── Cargo.toml                  # Workspace manifest + release LTO/strip profile
├── assets/                     # Transparent crab logo, wordmark banner, and app icon
├── config/default_config.toml  # Reference hardware, Ollama, UI & safety defaults
├── rules/builtin_core.md       # Baked Global Constitution (Index-0 KV-cached)
├── skills/<id>/SKILL.md        # 9 MECE Micro-Skills (embedded into binary at compile time)
└── crates/
    ├── raksaka-app/            # Native Win32 GUI binary (#![windows_subsystem = "windows"])
    ├── raksaka-core/           # Orchestrator, lifecycle state machine, skill audit, budgeter
    ├── raksaka-skills/         # 1-Click Baker, Micro-SKILL parser, hybrid BM25 router, CLI probe
    ├── raksaka-llm/            # Ollama client, vision pipeline, JSON repair, env checker
    ├── raksaka-guard/          # RAM/Pagefile/Thermal telemetry, hysteresis, orphan reaper
    ├── raksaka-memory/         # SQLite WAL + FTS5 store, checkpoints, undo snapshots, lessons
    └── raksaka-tools/          # SafetyGate, atomic patcher, Tree-sitter reader, search, shell
```
