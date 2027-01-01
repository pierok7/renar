# Security Policy

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `0.3.x` | Yes (active maintenance) |
| `0.2.x` | Bridge upgrade to `0.3.0` only |
| `< 0.2.0` | No |

---

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub Issues.**

Instead, use one of the following private channels:

1. **GitHub Security Advisories** (preferred): open a private advisory in this repository (`Security` → `Report a vulnerability`).
2. **Email:** `info@aqproject.it` with subject `[SECURITY] Renar <short summary>`.

Please include:
- A clear description of the vulnerability and potential impact.
- Minimal reproduction steps (using **synthetic/anonymized data only** — never real bank statements or vaults).
- Affected version and operating system.

We aim to acknowledge reports within **72 hours** and share a remediation plan or fix timeline as soon as verified.

---

## Offline Security Perimeter

Renar is designed around a strict `offline_local` security model:

- **Zero cloud / zero telemetry:** User financial data is stored exclusively in local encrypted vault files (`*.renarvault`).
- **Strict Content Security Policy (CSP):** `default-src 'self'; connect-src 'none'; object-src 'none'; base-uri 'self'; form-action 'none'; frame-ancestors 'none'`.
- **Cryptographic design:**
  - Key derivation: **Argon2id**
  - Vault encryption: **AES-256-GCM** authenticated encryption (`MNYV1`)
  - Memory hygiene: sensitive key material cleared with `zeroize`
  - Atomic writes with `0o600` file permissions on Unix systems
- **Hardened file I/O & imports:**
  - All vault/import operations verify `ensure_unlocked()` and `ensure_regular_file()` (symlink rejection).
  - Multi-format imports (`CSV`, `XLS`, `XLSX`, `PDF`) enforce strict resource limits (`MAX_IMPORT_BYTES = 64 MiB`, `MAX_IMPORT_ROWS = 100_000`, `MAX_IMPORT_COLS = 128`, `MAX_PDF_PAGES = 500`).

---

## Verifying Releases & Updater Public Key

Official updates are distributed from `https://github.com/pierok7/renar/releases/latest/download/latest.json` and signed with an **Ed25519 (Minisign)** key pair.

The only trusted public key embedded in `src-tauri/tauri.conf.json` is:

```text
dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEQwOTI0RDVCMUYyNzg2OTgKUldTWWhpY2ZXMDJTME96N3dhRTFRSG9lZXNKSkRuWnErSlFPd1lveU1LWU1RNTVTbHBwNDZva1YK
```

No private signing key is ever stored in this repository.

---

## Threat Model Summary

### In Scope
- Unauthorized offline reading/tampering of `.renarvault` or `.renarbak` files without the master password.
- Maliciously crafted import files (`CSV`, `XLS`, `XLSX`, `PDF`) targeting memory exhaustion, path traversal, or symlink attacks.
- Formula injection in exported spreadsheets (`CSV`/`XLSX`).
- Supply chain tampering in npm/Cargo dependencies or GitHub Actions workflows.
- Compromised update payloads lacking a valid Ed25519 signature.

### Out of Scope
- Compromised operating system, active keyloggers, or malware running with the same user privileges while the vault is unlocked.
- Forgotten master passwords (there is intentionally no backdoor or cloud recovery).
- Physical hardware side-channel attacks against an unlocked device.
