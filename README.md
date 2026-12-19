<p align="center">
  <img src="assets/icon.png" width="115" valign="middle" alt="Raksaka Code Crab Logo" />&nbsp;&nbsp;&nbsp;<img src="assets/banner.png" width="380" valign="middle" alt="Raksaka Code" />
</p>

<p align="center">
  <strong>Local LLM AI Coding Agent &amp; Lightweight OpenCode Alternative for Windows 11</strong><br/>
  Native Rust Win32 GUI (<code>~5 MB</code> Private RAM, Zero-CMD Launch) &bull; Universal <strong>Ollama, LM Studio &amp; llama.cpp</strong> (1B–32B+ Models) &bull; <strong>19 MECE Agent Skills</strong>
</p>

<p align="center">
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-1.98%2B-dea584?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.98+" /></a>
  <a href="https://www.microsoft.com/windows"><img src="https://img.shields.io/badge/Windows_11-Native_Win32-0078D6?style=flat-square&logo=windows11&logoColor=white" alt="Windows 11 Native" /></a>
  <img src="https://img.shields.io/badge/Private_RAM-~5_MB-2ea44f?style=flat-square" alt="~5 MB Private RAM" />
  <a href="https://ollama.com/"><img src="https://img.shields.io/badge/LLM-Ollama%20%7C%20LM%20Studio%20%7C%20llama.cpp-000000?style=flat-square&logo=ollama&logoColor=white" alt="Local LLM Providers" /></a>
  <img src="https://img.shields.io/badge/Skills-19_MECE_Embedded-7c3aed?style=flat-square" alt="19 MECE Skills" />
  <img src="https://img.shields.io/badge/CRT-Static_Zero--Deps-0ea5e9?style=flat-square" alt="Static CRT Zero-Deps" />
  <a href="https://github.com/xdaamar/RAKSAKA_CODE"><img src="https://img.shields.io/github/repo-size/xdaamar/RAKSAKA_CODE?style=flat-square&label=Repo" alt="xdaamar/RAKSAKA_CODE" /></a>
</p>

<p align="center">
  <a href="#why-raksaka-code">Why Raksaka?</a> &bull;
  <a href="#pro-llm-optimization--1-click-calibration">LLM Optimization</a> &bull;
  <a href="#19-built-in-mece-micro-skills">19 MECE Skills</a> &bull;
  <a href="#calm-rounded-win32-ui--hardware-guardian">UI &amp; Guardian</a> &bull;
  <a href="#quick-start-3-steps">Quick Start</a> &bull;
  <a href="#architecture">Architecture</a>
</p>

---

## Overview

**Raksaka Code** (`raksaka.exe`) is an ultra-lightweight, local-first **AI coding agent and defensive SAST security auditing desktop app for Windows 11**. Designed as a fast native alternative to heavy Electron/Node coding agents, it runs **100% locally** with **Ollama, LM Studio, and llama.cpp / Jan** across **1B–32B+ models** (such as `qwen3.5`, `gemma-4`, `llama3.1`, or `deepseek-r1`).

Instead of bundling Chromium, Electron, Tauri, or WebView2, Raksaka Code compiles to a single standalone Windows executable with static CRT linking (`+crt-static`) and all 19 default skills embedded inside the binary — idling at **`~5 MB` Private RAM** so your laptop's memory stays dedicated to **Flash Attention, Q8_0 KV-cache, and local LLM inference**.

---

## Why Raksaka Code?

| Dimension | Electron / Node AI Coding Agents | Raksaka Code (`raksaka.exe`) |
| :--- | :--- | :--- |
| **UI Runtime & RAM** | Chromium / WebView2 (`150–450+ MB` RAM) | Pure Rust + Native Win32 GDI (`~5 MB` Private RAM, `<= 15 MB` ceiling) |
| **Startup & Packaging** | Heavy runtime + VC++ Redist + asset folders | Single standalone `.exe` (`+crt-static`, zero console flash, embedded skills) |
| **LLM Providers** | Cloud API dependency or single-backend lock-in | Local multi-provider: **Ollama**, **LM Studio**, **llama.cpp / Jan** (`1B–32B+`) |
| **Context & Tool Budget** | Bloated `5,000+` token tool dumps that dilute local LLMs | Hybrid BM25 router + **Thinking-Mode Skill Auto-Discovery** (`<= 2` active skills, `<= 6` tools) |
| **Thermal & OOM Safety** | Unbounded loops and memory spikes on laptops | Real-time 1s Hardware Guardian, Protected LLM RAM Advisor, & `Pause / Break` cooldown |
| **Agent Memory & Safety** | Stateless prompts & risky shell commands | Live SQLite learning (`episodic_lessons` & `skill_corrections`), `SafetyGate`, atomic writes & 1-click Undo |

---

## Pro LLM Optimization & 1-Click Calibration

Raksaka Code separates **engine-level optimization** from **model-level calibration** so every local model performs at peak speed and accuracy without duplicating weights on disk:

1. **1-Click Ollama Engine Optimization (`env_checker`)** — Automatically checks and applies the four key Windows environment variables via `setx` (`CREATE_NO_WINDOW`) for 16 GB+ laptops:
   - `OLLAMA_FLASH_ATTENTION=1` — enables Flash Attention for faster prompt prefill and lower memory use
   - `OLLAMA_KV_CACHE_TYPE=q8_0` — halves KV-cache footprint versus `f16` (or `q4_0` on tight `12B+` rigs)
   - `OLLAMA_MAX_LOADED_MODELS=1` — prevents multiple models from fighting over RAM/VRAM
   - `OLLAMA_NUM_PARALLEL=1` — dedicates the full context window to your active coding session
2. **1-Click Calibrate & Bake (`baker.rs`)** — Creates a lightweight calibrated clone (`raksaka-<slug>`) via `POST /api/create` with **`0 MB` GGUF duplication** (or profile calibration for LM Studio / llama.cpp):
   - **Exact GQA KV-Cache Math:** Reads `block_count`, `head_count_kv`, and `key_length` from `/api/show` (`2 * L * n_kv * head_dim * bytes_per_elem`) to pick the largest safe `num_ctx` leaving `>= 2 GB` OS headroom.
   - **Precision Sampling & Threading:** Applies `min_p: 0.05`, `top_p: 1.0`, `top_k: 40`, `repeat_penalty: 1.08`, dynamic `num_keep`, `use_mmap: true`, and **physical CPU core `num_thread`** (avoiding SMT thrashing).
   - **3-Point Behavioral Benchmark Gate:** Verifies persona + `SKILL YANG DIPAKAI:` header, deterministic JSON tool-call formatting, and concise structured output — flipping the model badge from **Grey** to **Blue Verified**.
3. **Zero-Tool Fast Path & 3-Block Staged Inference** — Simple chat skips tool schemas entirely for instant replies; multi-step tasks run in **Block 1 (Micro-Plan & Routing)** → **Block 2 (Eksekusi Terarah + Stage-Boundary Pruning)** → **Block 3 (Sintesis & Verifikasi)**.
4. **Auto-Continue Full-Answer Preservation** — Detects `done_reason == "length"` and seamlessly continues mid-sentence, preserving the complete combined answer across `SkillAuditVerifier` and SQLite history.
5. **Live Runtime Learning** — Automatically distills user corrections into `episodic_lessons` (FTS5 BM25 recall) and recovered tool failures into `skill_corrections` so your local agent improves over time.

---

## 19 Built-in MECE Micro-Skills

Every skill in `skills/<id>/SKILL.md` (and embedded directly inside `raksaka.exe`) follows a strict 4-block contract (`WHEN`, `COMMANDS`, `ANTI-PATTERNS`, `OUTPUT CONTRACT`) capped at **`<= 450` tokens** so local models never suffer attention dilution.

| # | Skill ID | Source / Inspiration | Purpose |
| :-: | :--- | :--- | :--- |
| 1 | `web-client` | Built-in `reqwest` → `vercel-labs/agent-browser` | Tier-1 HTTP/API/security header inspection (`<5 MB`), Tier-2 JS/SPA automation |
| 2 | `structural-code` | `ast-grep` (`sg`) + Tree-sitter | AST pattern search, symbol outlines, and structural refactoring |
| 3 | `sec-audit` | Built-in Pure-Rust SAST / `semgrep` | Defensive OWASP Top 10 / CWE code auditing & remediation patches |
| 4 | `live-docs` | Built-in fetcher / `ctx7` | Up-to-date library/API documentation lookup with 24h SQLite cache |
| 5 | `systematic-debug` | Scientific Debug Protocol | Reproduce → Root Cause → Minimal Patch → Verify + Loop Breaker |
| 6 | `spec-verify` | Micro-Spec Protocol | 3–5 atomic implementation steps with mandatory build/test proof |
| 7 | `visual-inspector` | Native Multimodal Vision | UI screenshot, mockup, and diagram analysis (model-dependent) |
| 8 | `local-data` | `duckdb` / `sqlite3` CLI | Read-only SQL analytics on CSV, JSON, Parquet, SQLite, and logs |
| 9 | `git-ops` | `git` CLI | Local status, diff inspection, branching, commits, and safe rollback |
| 10 | `dependency-audit` | Built-in manifest scanner | Wildcard/unpinned/supply-chain audit across Cargo, npm, pip, and Go |
| 11 | `memory-graph` | Built-in reference graph | Cross-file import/symbol mapping and episodic lesson recall |
| 12 | `test-runner` | Built-in runner wrapper | Focused test execution (`cargo test`, `npm test`, `pytest`, `go test`) |
| 13 | `perf-profiler` | Built-in static scanner | Nested loops, hot allocations, sync-in-async, and N+1 SQL checks |
| 14 | `playwright-browser` | `microsoft/playwright` & `vercel-labs/agent-browser` | Headless/headed browser E2E testing, DOM snapshots, console error capture |
| 15 | `cli-anything` | `HKUDS/CLI-Anything` | Build and invoke deterministic `--json` CLI harnesses for GUI software |
| 16 | `github-ops` | `cli/cli` (`gh`) | PR creation/review, issue triage, Actions CI logs, and release status |
| 17 | `python-uv-ruff` | `astral-sh/uv` & `astral-sh/ruff` | Ultra-fast Python script execution (`uv run`/`uvx`) and `ruff` lint/format |
| 18 | `code-intelligence` | `bartolli/codanna` & `tirth8205/code-review-graph` | Cross-file call-graph tracing & impact analysis before refactors |
| 19 | `anti-slop-craft` | `miqdadbadjuber/anti-slop` & `obra/superpowers` | Strict clean-code review removing boilerplate, stubs, and hallucinated imports |

### 2-Layer Dynamic Thinking-Mode Skill Discovery

Raksaka never dumps all 19 skills into your context window. Instead, it uses a **2-layer dynamic loader**:
1. **Compact `[SKILL_CATALOG]` + `load_skill(skill_id)` Tool** — Gives the model a tiny 1-line index of available skills and an explicit on-demand tool to pull a full Micro-SKILL when needed.
2. **Automatic `<think>`-Block Discovery (`route_from_thinking`)** — Scans the model's reasoning stream mid-turn for explicit skill mentions or high trigger/BM25 relevance, automatically injecting up to 2 newly needed skills without bloating idle prompts.

### 1-Click GitHub Skill Installer

Install community or custom `SKILL.md` skills directly from the **Skills & Info** tab (`Ctrl+4`): paste any `owner/repo`, GitHub blob URL, or raw URL — Raksaka validates the 4-block format and token cap (synthesizing a clean Micro-SKILL if only a `README.md` is found), saves it to `%LOCALAPPDATA%\RaksakaCode\skills\<id>\SKILL.md`, and hot-reloads it into the router immediately.

---

## Calm Rounded Win32 UI & Hardware Guardian

A distraction-free, rounded Dark Slate desktop interface across **4 tabs** (`Ctrl+1`–`Ctrl+4`):

- **Tab 1 — Workspace (`Ctrl+1`):** Streaming chat with real-time **Markdown-to-PlainText** rendering (64-byte lookahead, zero flicker, isolated monospace code boxes with 1-click Copy), explicit **`[Thinking: ON/OFF]`** toggle + collapsible Thinking Accordion, **Vision/Image import** (`Ctrl+V` / drag & drop / file dialog), **Workspace switcher**, inline Approval Cards, and **Local SQLite Session Manager** (live size badges, load, delete + disk reclaim).
- **Tab 2 — Models & Training (`Ctrl+2`):** Multi-provider auto-discovery (`Ollama`, `LM Studio`, `llama.cpp / Jan`) with RAM-fit indicators, **5-Stage Training Console** with live logs, **Grey/Blue Verified** badges, and **Protected LLM Process RAM Advisor** (safely lists heavy user apps `>= 80 MB` to close while shielding OS and LLM host processes).
- **Tab 3 — Monitor (`Ctrl+3`):** Kali/`btop`-style **1-second real-time** segmented gauges (`CPU`, `RAM`, `SWAP`, `THERMAL`, `CTX`, `APP RAM`), dual 180-sample sparklines, live `is_llm_busy` RAM-delta indicator, **Pause / Break / Unload (`keep_alive=0`)** cooldown controls, and filterable diagnostics log feed.
- **Tab 4 — Skills & Info (`Ctrl+4`):** Scrollable manager for all **19+ MECE skills** (status badges, `ON/OFF` toggles, **1-Click Missing CLI auto-repair**), the **GitHub Skill Installer** card, and profile/calibration controls.

---

## Quick Start (3 Steps)

### 1. Install Raksaka Code (Windows 10/11 x64)
Download **`RaksakaCode-Setup-1.0.2-x64.exe`** from **[GitHub Releases](https://github.com/xdaamar/RAKSAKA_CODE/releases)** and verify against `SHA256SUMS.txt`. Installs per-user to `%LOCALAPPDATA%\Programs\RaksakaCode` with zero admin prompt and zero VC++ Redistributable required.

### 2. Start a Local LLM Provider
Install [Ollama](https://ollama.com/), [LM Studio](https://lmstudio.ai/), or `llama.cpp`, and pull any `1B–32B+` model that fits your RAM:
```powershell
ollama pull <your-model-id>   # e.g. qwen3.5:9b, gemma-4:12b, llama3.1:8b
```

### 3. Onboard & Calibrate
Launch **Raksaka Code** (Start Menu or Desktop shortcut), complete the first-run setup card (display name + workspace folder), then open **Models & Training** (`Ctrl+2`) to apply **1-Click Ollama Optimization** and run **Calibrate & Bake** to flip your model badge to **Blue Verified**.

---

## Architecture

A clean **7-crate Cargo workspace** keeping the GUI thin and the engine testable:

```text
RAKSAKA_CODE/
├── .cargo/config.toml            # Static CRT (+crt-static) for zero-dep Windows portability
├── .github/workflows/            # GitHub Actions Windows x64 release workflow
├── assets/                       # Transparent crab logo, banner, app icon, verified seals
├── installer/raksaka_setup.iss   # Inno Setup 6 per-user Windows installer
├── rules/builtin_core.md         # Baked Global Constitution (KV-cached Index-0)
├── scripts/build_release.ps1     # Release EXE + Inno Setup + SHA256SUMS packager
├── skills/<id>/SKILL.md          # 19 MECE Micro-Skills (embedded at compile time)
└── crates/
    ├── raksaka-app/              # Native Win32 GUI (#![windows_subsystem = "windows"])
    ├── raksaka-core/             # Orchestrator, 3-block loop, SkillAudit, live learning, budgeter
    ├── raksaka-skills/           # 5-stage Baker, manifest validator, BM25 router, GitHub/CLI installers
    ├── raksaka-llm/              # Multi-provider discovery, GQA KV math, Ollama/OpenAI-compat, vision
    ├── raksaka-guard/            # 1s RAM/thermal telemetry, hysteresis, physical cores, process advisor
    ├── raksaka-memory/           # SQLite WAL + FTS5 lessons, sessions, checkpoints, undo snapshots
    └── raksaka-tools/            # SafetyGate, atomic patcher, Tree-sitter, SAST, live-docs, test/perf
```

<details>
<summary><strong>Build from Source (Developers / CI)</strong></summary>

- **OS:** Windows 10 / 11 (x64)
- **Toolchain:** Rust `1.98+` (`x86_64-pc-windows-msvc`)

```powershell
git clone https://github.com/xdaamar/RAKSAKA_CODE.git
cd RAKSAKA_CODE

cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release -p raksaka-app
.\scripts\build_release.ps1 -Version 1.0.2
```

</details>

---

## Contributing & Security

- Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) for setup, coding guidelines (`<= 15 MB` RAM, `CREATE_NO_WINDOW`, UTF-8 safety, `<= 450` token skills), and PR checks.
- For defensive scope guarantees and vulnerability reporting, see [SECURITY.md](SECURITY.md).
- Released under the [MIT License](LICENSE).
