<p align="center">
  <img src="assets/icon.png" width="115" valign="middle" alt="Raksaka Code Crab Logo" />&nbsp;&nbsp;&nbsp;<img src="assets/banner.png" width="380" valign="middle" alt="Raksaka Code" />
</p>

<p align="center">
  <strong>Local-First, Hardware-Aware AI Coding &amp; Defensive Security Auditing Desktop Agent for Windows 11</strong><br/>
  Pure Rust + Native Win32 GUI (<code>~4.9 MB</code> Private RAM, Zero-CMD Launch) &bull; Universal Local LLMs (Ollama, LM Studio, llama.cpp &bull; 1B–32B+)
</p>

<p align="center">
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-1.98%2B-dea584?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.98+" /></a>
  <a href="https://www.microsoft.com/windows"><img src="https://img.shields.io/badge/Windows_11-Native_Win32-0078D6?style=flat-square&logo=windows11&logoColor=white" alt="Windows 11 Native" /></a>
  <img src="https://img.shields.io/badge/Private_RAM-~4.9_MB-2ea44f?style=flat-square" alt="~4.9 MB Private RAM" />
  <a href="https://ollama.com/"><img src="https://img.shields.io/badge/LLM-Ollama%20%7C%20LM%20Studio%20%7C%20llama.cpp-000000?style=flat-square&logo=ollama&logoColor=white" alt="Local LLM Providers" /></a>
  <img src="https://img.shields.io/badge/Skills-13_MECE_Embedded-7c3aed?style=flat-square" alt="13 MECE Skills" />
  <img src="https://img.shields.io/badge/CRT-Static_Zero--Deps-0ea5e9?style=flat-square" alt="Static CRT Zero-Deps" />
  <a href="https://github.com/xdaamar/RAKSAKA_CODE"><img src="https://img.shields.io/github/repo-size/xdaamar/RAKSAKA_CODE?style=flat-square&label=Repo" alt="xdaamar/RAKSAKA_CODE" /></a>
</p>

<p align="center">
  <a href="#why-raksaka-code">Why Raksaka?</a> &bull;
  <a href="#key-features">Key Features</a> &bull;
  <a href="#13-default-mece-micro-skills">13 MECE Skills</a> &bull;
  <a href="#quick-start--download">Download &amp; Quick Start</a> &bull;
  <a href="#project-structure">Project Structure</a>
</p>

---

## Overview

**Raksaka Code** (`raksaka.exe`) is a native Windows 11 (x64) desktop coding and defensive security auditing agent engineered from the ground up for laptops and workstations running local LLMs (**1B–32B+** via **Ollama**, **LM Studio**, or **llama.cpp / Jan**, e.g. `qwen3.5`, `gemma-4`, `llama3.1`, or `deepseek-r1`).

Instead of wrapping a Chromium browser via Electron, Tauri, or WebView2, `raksaka.exe` compiles to a **single ~8.0 MB standalone executable** with static CRT linking (`+crt-static`) and embedded default skills — consuming **`~4.9 MB` Private RAM** at idle so your memory stays free for your model's KV-cache.

---

## Why Raksaka Code?

| Dimension | Heavy Cloud / Electron Agents | Raksaka Code (`raksaka.exe`) |
| :--- | :--- | :--- |
| **UI Runtime** | Electron / Chromium / WebView2 (`150–400+ MB` RAM) | Pure Win32 + GDI/DirectWrite (`~4.9 MB` Private RAM, `<= 15 MB` ceiling) |
| **Distribution** | Installer + VC++ Redistributable + asset folders | Single standalone `.exe` (`+crt-static`, embedded skills & rules) |
| **LLM Execution** | Cloud API dependency, subscription & telemetry | 100% Local multi-provider (Ollama, LM Studio, llama.cpp • 1B–32B+) |
| **Prompt & Skill Budget** | Bloated `5,000+` token prompts diluting local models | Hybrid BM25 router capping `<= 2` MECE skills & `<= 6` tools per turn (`<= 4` on tight 12B+) |
| **Hardware Safety** | Unchecked spawns, OOM/thermal throttling on laptops | Non-aggressive 3-tier thermal/RAM Guardian + Pause / Break / Unload (`keep_alive=0`) |
| **Security & Undo** | Ad-hoc shell execution | Deterministic `SafetyGate` + two-phase atomic writes + 1-click Undo Last Turn |

---

## Key Features

- **4-Tab Native Win32 UI:** Clean, zero-clipping Dark Slate interface across **Workspace**, **Models & Training**, **Monitor** (Kali/`btop`-style segmented gauges & sparklines), and **Skills & Info** (`Ctrl+1`–`Ctrl+4`).
- **Multi-Provider Auto-Detect & Adaptive KV Math:** Automatically probes local **Ollama**, **LM Studio**, and **llama.cpp / Jan** endpoints with exact GQA KV-cache sizing, RAM-fit estimation (`Optimal` / `Tight` / `Risk OOM`), and physical-core `num_thread` tuning.
- **5-Stage Training Console & Verified Grey/Blue Badges:** Compiles `rules/builtin_core.md` into `raksaka-*` via `POST /api/create` (or OpenAI-compatible profile calibration) with `num_keep`, `min_p`, `num_batch`, live `0%–100%` stage logs, and anti-aliased **Grey** → **Blue** seal badges.
- **System Stability & Process RAM Advisor:** Scans heavy non-OS user processes (`>= 80 MB`) with safe `WM_CLOSE` or confirmed termination to free RAM headroom before loading larger models, paired with 3-tier thermal/RAM Guardian and **Pause / Break / Unload (`keep_alive=0`)**.
- **Hideable Thinking & Clean Plaintext Streaming:** `ThinkStreamInterceptor` collapses `<think>` / `message.thinking` into a toggleable summary pill by default; `MdToPlainStreamFormatter` (64-byte lookahead) converts raw Markdown into clean plaintext with isolated monospace code boxes and 1-click copy.
- **Vision Pipeline + `[WARN][VISION]` Logging:** Pre-flight `/api/show` capability probe rejects text-only models with an explicit `[WARN][VISION]` log, resizes images to `<= 1024px`, and immediately `drop()`s base64 buffers after dispatch.
- **13 MECE Skills + Dynamic Router (`< 2 ms`):** Deterministic + BM25 skill router enforcing `<= 2` active skills and `<= 6` tools per turn, with automatic fallback to embedded default skills when running standalone.

---

## 13 Default MECE Micro-Skills

Each skill in `skills/<id>/SKILL.md` (and embedded inside `raksaka.exe`) follows a strict 4-block format (`WHEN`, `COMMANDS`, `ANTI-PATTERNS`, `OUTPUT CONTRACT`) capped at `<= 450` tokens:

| # | Skill ID | Engine / CLI | Exclusive Domain |
| :-: | :--- | :--- | :--- |
| 1 | `web-client` | Built-in Rust HTTP (`reqwest`/`xh`) → `agent-browser` | Tier-1 REST/GraphQL/header inspection (`<5 MB`), Tier-2 JS/SPA interaction |
| 2 | `structural-code` | `ast-grep` (`sg`) + Tree-sitter | AST-based code search, symbol outline, and structural multi-file refactor |
| 3 | `sec-audit` | Built-in Pure-Rust SAST / `semgrep` | Defensive OWASP/CWE SAST, taint review, and remediation patches |
| 4 | `live-docs` | Built-in Pure-Rust fetcher / `ctx7` CLI | Up-to-date library/API documentation lookup with 24h SQLite cache |
| 5 | `systematic-debug` | Scientific Debug Protocol | Reproduce → Root Cause → Minimal Patch → Verify + Loop Breaker |
| 6 | `spec-verify` | Micro-Spec Protocol | 3–5 atomic planning steps + mandatory build/test verification proof |
| 7 | `visual-inspector` | Native Multimodal Vision (model-dependent) | UI screenshot, mockup, and architecture diagram inspection |
| 8 | `local-data` | `duckdb` / `sqlite3` CLI | Read-only SQL queries on CSV, JSON, Parquet, SQLite, and log files |
| 9 | `git-ops` | `git` / `gh` CLI | Diff inspection, structured commits, branching, and safe rollback |
| 10 | `dependency-audit` | Built-in Pure-Rust manifest audit | Wildcard/unpinned/supply-chain review across Cargo, npm, pip, Go |
| 11 | `memory-graph` | Built-in cross-file reference graph | Symbol import/reference mapping & episodic recall |
| 12 | `test-runner` | Built-in test runner wrapper | Focused unit/integration test execution (`cargo`, `npm`, `pytest`, `go`) |
| 13 | `perf-profiler` | Built-in static hotspot scanner | Loop/allocation/sync-in-async/N+1 SQL performance checks |

---

## Quick Start &amp; Download

### 1. Download Raksaka Code (Windows 10/11 x64)

Download the latest Windows installer from **[GitHub Releases](https://github.com/xdaamar/RAKSAKA_CODE/releases)**:

- **Windows Setup Installer:** `RaksakaCode-Setup-1.0.2-x64.exe` (per-user `%LOCALAPPDATA%\Programs\RaksakaCode`, zero admin/UAC prompt, Start Menu + Desktop shortcut, zero VC++ Redistributable required)

Verify checksum against `SHA256SUMS.txt` attached to each release.

### 2. Prepare a Local LLM Provider (1B–32B+)

Install [Ollama](https://ollama.com/), [LM Studio](https://lmstudio.ai/), or `llama.cpp`, and pull any coding/reasoning model that fits your RAM (for example, a 9B or 12B model on 16 GB RAM):

```powershell
# Example models (pick any 1B–32B+ model supported by your provider)
ollama pull <your-model-id>   # e.g. qwen3.5:9b, gemma-4:12b, llama3.1:8b

# Recommended environment settings for local Ollama instances
setx OLLAMA_FLASH_ATTENTION 1
setx OLLAMA_KV_CACHE_TYPE q8_0
setx OLLAMA_MAX_LOADED_MODELS 1
setx OLLAMA_NUM_PARALLEL 1
```

### 3. First-Run Onboarding &amp; Calibration

1. Launch `raksaka.exe` (double-click, zero console window) and complete the first-launch setup card (your display name + workspace folder).
2. Open **Models &amp; Training** (`Ctrl+2`) — or click the model selector pill in **Workspace** — to review detected Ollama / LM Studio / llama.cpp models, free RAM with the **Process RAM Advisor**, and click **[Mulai Training &amp; Kalibrasi]** to flip the badge from **Grey** to **Blue Verified**.
3. Start coding or auditing your workspace!

<details>
<summary><strong>Build from Source (Developers / CI)</strong></summary>

- **OS:** Windows 10 / 11 (x64)
- **Toolchain:** Rust `1.98+` (`cargo`, MSVC target — `.cargo/config.toml` enables `+crt-static`)

```powershell
git clone https://github.com/xdaamar/RAKSAKA_CODE.git
cd RAKSAKA_CODE

# Run full test suite & lints
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Build standalone portable binary (zero external DLL/folder deps)
cargo build --release -p raksaka-app

# Package Windows Setup EXE (Inno Setup 6) and SHA256SUMS.txt
.\scripts\build_release.ps1 -Version 1.0.2
```

</details>

---

## Project Structure

```text
RAKSAKA_CODE/
├── .cargo/config.toml          # Static CRT (+crt-static) for zero-dep Windows portability
├── .github/workflows/          # GitHub Actions release workflow (Windows x64)
├── Cargo.toml                  # Workspace manifest + release LTO/strip profile
├── LICENSE                     # MIT License
├── assets/                     # Transparent crab logo, banner, app icon, verified seals
├── installer/raksaka_setup.iss # Inno Setup 6 per-user Windows installer script
├── rules/builtin_core.md       # Baked Global Constitution (Index-0 KV-cached)
├── scripts/build_release.ps1   # Windows Setup EXE + SHA256SUMS packager
├── skills/<id>/SKILL.md        # 13 MECE Micro-Skills (embedded into binary at compile time)
└── crates/
    ├── raksaka-app/            # Native Win32 GUI binary (#![windows_subsystem = "windows"])
    ├── raksaka-core/           # Orchestrator, lifecycle state machine, skill audit, budgeter
    ├── raksaka-skills/         # 5-stage Baker, Micro-SKILL parser, hybrid BM25 router, CLI probe
    ├── raksaka-llm/            # Multi-provider discovery, Ollama/OpenAI-compat client, vision
    ├── raksaka-guard/          # RAM/Pagefile/Thermal telemetry, hysteresis, process advisor
    ├── raksaka-memory/         # SQLite WAL + FTS5 store, calibration registry, undo snapshots
    └── raksaka-tools/          # SafetyGate, atomic patcher, Tree-sitter reader, search, shell
```
