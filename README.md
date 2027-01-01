<p align="center">
  <img src="src/assets/renar-logo-light.png" alt="Renar Logo" width="240" />
</p>

<h1 align="center">Renar</h1>

<p align="center">
  <strong>100% offline personal finance manager with local AES-256-GCM encryption.</strong><br />
  No cloud. No accounts. No telemetry. Your financial data never leaves your device.
</p>

<p align="center">
  <a href="https://github.com/pierok7/renar/releases/latest"><img src="https://img.shields.io/github/v/release/pierok7/renar?label=release" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-blue.svg" alt="License: GPL-3.0-only" /></a>
  <a href="https://github.com/pierok7/renar/actions/workflows/ci.yml"><img src="https://github.com/pierok7/renar/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <img src="https://img.shields.io/badge/mode-100%25%20offline-success.svg" alt="100% Offline" />
</p>

<p align="center">
  🇬🇧 English &nbsp;|&nbsp; <a href="README.it.md">🇮🇹 Italiano</a>
</p>

---

## Features

- **100% Offline & Local-First Vault:** Encrypted SQLite database stored directly on your computer (`*.renarvault`). Strict CSP (`connect-src 'none'`) guarantees zero network requests from the application UI.
- **Strong Encryption at Rest:** Password-based key derivation with **Argon2id**, authenticated encryption with **AES-256-GCM**, memory zeroization (`zeroize`), and atomic file writes with `0o600` permissions on Unix.
- **Accounts, Multi-Currency & Transfers:** Manage checking accounts, cards, cash, savings, and investments with atomic internal transfers (`giroconti`) and integer-cent (`i64`) accounting.
- **Guided Multi-Format Import (`CSV`, `XLS`, `XLSX`, `PDF`):** Pure-Rust, 100% offline wizard powered by `calamine` and `lopdf`:
  - Separate **`Income` (`Colonna Entrate`, normalized `+abs`)** and **`Expense` (`Colonna Uscite`, normalized `-abs`)** column mapping.
  - Textual bank statement **PDF** extraction that isolates transactions and skips headers/totals.
  - **Period filter** during preview (`Monthly` / `Quarterly` / `Semiannual` / `Annual` / `Custom`).
  - Excel serial date support, 2-digit year parsing (`DD/MM/YY`, `MM/DD/YY`, `DD.MM.YY`), and silent skipping of empty rows.
- **Budgets, Recurring Rules & Reports:** Anchor-day-preserving recurring transactions, category budgets, cashflow charts, and cross-platform printing.
- **Encrypted Backup & Restore:** Self-contained `.renarbak` archives with SHA-256 integrity checks.
- **Signed Auto-Updates (Opt-in):** Updates are fetched only on user check from GitHub Releases and verified against an embedded **Ed25519** public key (`latest.json`).

---

## Security Architecture

| Layer | Implementation |
| :--- | :--- |
| **Vault format & encryption** | SQLite encrypted at rest (`MNYV1`), **AES-256-GCM** + **Argon2id** KDF |
| **Key hygiene** | Secret material cleared from memory via `zeroize`; constant-time checks via `subtle` |
| **Network perimeter** | `offline_local` — CSP `connect-src 'none'`; no analytics, no cloud sync |
| **File & I/O hardening** | `ensure_unlocked()`, `ensure_regular_file()` (symlink rejection), atomic writes |
| **Import safety limits** | `MAX_IMPORT_BYTES = 64 MiB`, `MAX_IMPORT_ROWS = 100,000`, `MAX_IMPORT_COLS = 128`, `MAX_PDF_PAGES = 500` |
| **Update verification** | **Ed25519** Minisign signatures verified before applying any update |
| **Supply chain** | `npm audit --omit=dev`, `cargo audit`, GitHub Actions pinned to SHA-40 |

For vulnerability reporting and the full threat model, see [SECURITY.md](SECURITY.md).

---

## Download (Windows & macOS)

Download the latest signed installers from the [GitHub Releases](https://github.com/pierok7/renar/releases/latest) page:

- **Windows (x64):** `.msi` or `.exe` (NSIS installer)
- **macOS (Universal — Apple Silicon & Intel):** `.dmg` (minimum macOS 10.15)

> **Migrating from `v0.2.x`?** Release `v0.3.0` is published as a bridge mirror to `pierok7/renar-releases` so existing clients update seamlessly. From `v0.3.0` onward, all updates are served directly from `pierok7/renar`.

### First Launch Notes (SmartScreen / Gatekeeper)

Because Renar is an independent open source project without paid OS code-signing certificates yet, your operating system may show an unverified publisher warning on first launch:

- **Windows (SmartScreen):** Click **More info** → **Run anyway**.
- **macOS (Gatekeeper):** Move **Renar.app** to **Applications**, right-click it → **Open** → confirm **Open** (or remove the quarantine attribute if needed).

Always download installers exclusively from [github.com/pierok7/renar/releases](https://github.com/pierok7/renar/releases).

---

## Build from Source

### Prerequisites

- **Node.js** 22+ and `npm`
- **Rust** (stable toolchain) + platform Tauri prerequisites ([Tauri v2 docs](https://v2.tauri.app/start/prerequisites/))

### Commands

```bash
# Install frontend dependencies
npm ci

# Typecheck, unit tests, and production frontend build
npx tsc --noEmit
npx vitest run
npm run build

# Run Rust core domain tests (headless-friendly, no GUI libs required)
cargo test --manifest-path src-tauri/Cargo.toml -p renar-core

# Run full Rust workspace tests
cargo test --manifest-path src-tauri/Cargo.toml --workspace

# Build desktop app bundle
npm run tauri build
```

---

## Architecture Decisions (ADR)

Design choices are documented in [`docs/ADR/`](docs/ADR/):

- [ADR-001](docs/ADR/ADR-001-architettura-fondativa.md) — Foundational offline-first architecture
- [ADR-002](docs/ADR/ADR-002-rebrand-renar-golden-ux-e-updater.md) — Renar rebrand, UX, and signed updater
- [ADR-003](docs/ADR/ADR-003-stampa-multipiattaforma.md) — Cross-platform printing
- [ADR-004](docs/ADR/ADR-004-integrita-contabile-multivaluta-e-giroconti.md) — Accounting integrity, multi-currency, and transfers
- [ADR-005](docs/ADR/ADR-005-hardening-io-transazionalita-ricorrenze-v3-e-supply-chain.md) — I/O hardening, transactions, recurring rules v3, and supply chain
- [ADR-006](docs/ADR/ADR-006-modularizzazione-core-frontend-e-ottimizzazione-asset.md) — `renar-core` extraction, modularization, and asset optimization
- [ADR-007](docs/ADR/ADR-007-transizione-opensource-repo-unico.md) — Open source transition (`GPL-3.0-only`) & single-repo consolidation
- [ADR-008](docs/ADR/ADR-008-importazione-guidata-multiformato-entrate-uscite.md) — Guided multi-format import (`CSV`/`XLS`/`XLSX`/`PDF`) with Income/Expense columns

---

## Contributing & License

Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a Pull Request.

Renar is free and open source software licensed under the **GNU General Public License v3.0 only (`GPL-3.0-only`)**. See [LICENSE](LICENSE) for the full text.
