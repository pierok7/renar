# Contributing to Renar

Thank you for your interest in contributing to **Renar**!

By contributing to this repository, you agree that your contributions will be licensed under the **GNU General Public License v3.0 only (`GPL-3.0-only`)**.

---

## Privacy Rule (Mandatory)

**Never commit, attach, or paste real financial data** into code, tests, fixtures, screenshots, issues, or Pull Requests.

- Do **not** include real bank statements (`*.pdf`, `*.xls`, `*.xlsx`, `*.csv`), real vaults (`*.renarvault`, `*.renarbak`), account numbers, IBANs, or personal names.
- Use only synthetic/anonymized test fixtures.
- Never commit private signing keys, tokens, or local machine paths.

---

## Local Development & Tests

### Prerequisites

- **Node.js** 22+ and `npm`
- **Rust** stable toolchain (plus [Tauri v2 system prerequisites](https://v2.tauri.app/start/prerequisites/) for full desktop builds)

### Verification Commands

Run these checks before opening a Pull Request:

```bash
# 1. Frontend
npm ci
npm audit --omit=dev
npx tsc --noEmit
npx vitest run
npm run build

# 2. Rust core (headless, no GUI dependencies)
cargo test --manifest-path src-tauri/Cargo.toml -p renar-core

# 3. Full Rust workspace (Windows/macOS or Linux with Tauri system libs)
cargo test --manifest-path src-tauri/Cargo.toml --workspace
```

---

## Architecture Decision Records (ADR)

Significant architectural changes — especially those affecting encryption, vault schema, backup/restore, import/export safety limits, or packaging — require an ADR in `docs/ADR/` before implementation.

1. Copy the structure of the latest ADR in `docs/ADR/`.
2. Number it sequentially (e.g., `ADR-009-short-title.md`).
3. Include context, alternatives considered, detailed design, security/data impact, affected files, and deterministic verification criteria.

---

## Pull Request Process

1. Fork the repository and create a feature branch from `main`.
2. Keep changes focused and minimal; avoid mixing unrelated refactors.
3. Add or update unit tests for any new logic or bug fix.
4. Ensure all checks in `.github/workflows/ci.yml` pass (no secrets are required for CI).
5. Open a Pull Request describing **what** changed, **why**, and **how** you verified it.

For security vulnerabilities, do **not** open a public Issue or PR — follow [SECURITY.md](SECURITY.md).
