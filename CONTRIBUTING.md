# Contributing to Raksaka Code

Thank you for your interest in contributing to **Raksaka Code**!

## Development Setup

- **OS:** Windows 10 / 11 (x64)
- **Toolchain:** Rust `1.98+` (`cargo`, `x86_64-pc-windows-msvc` target)
- **Optional:** [Inno Setup 6](https://jrsoftware.org/isinfo.php) for packaging the Windows installer

```powershell
git clone https://github.com/xdaamar/RAKSAKA_CODE.git
cd RAKSAKA_CODE
```

## Verification Before Opening a PR

All pull requests should pass the full test suite and Clippy with warnings denied:

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

To build the release executable locally:

```powershell
cargo build --release -p raksaka-app
```

## Engineering Guidelines

- **Memory Ceiling:** Keep `raksaka.exe` `<= 15 MB` Private Working Set at idle (no WebView2/Electron/WGPU, bounded ring buffers in UI state).
- **Zero Console Flashes:** Any spawned Windows subprocess must set `CREATE_NO_WINDOW` (`0x0800_0000`).
- **UTF-8 Safety:** Never slice strings at arbitrary byte offsets; use `is_char_boundary`, `get(..)`, or `chars()`.
- **Skill Budget:** Every `skills/<id>/SKILL.md` must stay `<= 450` estimated tokens with all four required blocks (`WHEN`, `COMMANDS`, `ANTI-PATTERNS`, `OUTPUT CONTRACT`).
- **Defensive Scope Only:** Raksaka Code strictly prohibits offensive exploitation payloads, malware generation, or unauthorized active attack tooling.

## Pull Request Process

1. Create a focused branch from `main`.
2. Keep commits concise using Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`).
3. Include unit tests for bug fixes or new behavior.
4. Open a PR describing the problem, solution, and verification results.
