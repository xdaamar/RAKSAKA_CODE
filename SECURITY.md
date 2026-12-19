# Security Policy

## Scope & Design Guarantees

Raksaka Code is a **local-first, defensive-only** AI coding and security auditing desktop agent:

- **100% Local Execution:** No telemetry, analytics, or cloud sync. Network requests only go to local LLM providers (`localhost`) or explicit user-triggered tools (`web-client`, `live-docs`).
- **Deterministic Safety Gate:** Tool calls are classified in Rust (`Safe` / `ConfirmRequired` / `Blocked`) before execution. Critical OS paths (`C:\Windows`, `C:\Program Files`, registry hives, recursive root deletes) are hard-blocked regardless of model output.
- **No Offensive Tooling:** Raksaka Code does not ship exploit generators, offensive payloads, or automated attack wrappers.
- **Two-Phase Atomic Writes & Undo:** File edits use `.tmp` + atomic rename with pre-edit undo snapshots in local SQLite.
- **Process Protection:** The Process RAM Advisor protects Windows system processes and local LLM host processes from accidental termination.

## Reporting a Vulnerability

If you discover a security vulnerability in Raksaka Code (such as a `SafetyGate` bypass, path traversal, command injection, or unintended network/process exposure), **please do not open a public issue**.

Instead, report it privately via **GitHub Security Advisories**:

1. Go to the repository's **Security** tab on GitHub.
2. Click **Report a vulnerability**.
3. Include a clear description, reproduction steps, affected version, and suggested remediation if available.

We aim to acknowledge reports within **72 hours** and coordinate a fix before public disclosure.
