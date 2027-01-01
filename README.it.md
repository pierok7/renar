<p align="center">
  <img src="src/assets/renar-logo-light.png" alt="Logo Renar" width="240" />
</p>

<h1 align="center">Renar</h1>

<p align="center">
  <strong>Gestione finanze personali 100% offline con cifratura locale AES-256-GCM.</strong><br />
  Nessun cloud. Nessun account. Nessuna telemetria. I tuoi dati finanziari non lasciano mai il dispositivo.
</p>

<p align="center">
  <a href="https://github.com/pierok7/renar/releases/latest"><img src="https://img.shields.io/github/v/release/pierok7/renar?label=release" alt="Ultima Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-blue.svg" alt="Licenza: GPL-3.0-only" /></a>
  <a href="https://github.com/pierok7/renar/actions/workflows/ci.yml"><img src="https://github.com/pierok7/renar/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <img src="https://img.shields.io/badge/mode-100%25%20offline-success.svg" alt="100% Offline" />
</p>

<p align="center">
  <a href="README.md">🇬🇧 English</a> &nbsp;|&nbsp; 🇮🇹 Italiano
</p>

---

## Funzionalità principali

- **Vault 100% Offline e Locale:** Database SQLite cifrato salvato localmente (`*.renarvault`). La CSP restrittiva (`connect-src 'none'`) impedisce qualsiasi richiesta di rete dall'interfaccia grafica.
- **Cifratura Robusta at-Rest:** Derivazione chiave con **Argon2id**, cifratura autenticata **AES-256-GCM**, azzeramento memoria sensibile (`zeroize`) e scritture atomiche su disco con permessi `0o600` su Unix.
- **Conti, Multi-Valuta e Giroconti:** Gestione di conti correnti, carte, contanti, risparmi e investimenti con giroconti atomici e contabilità intera in centesimi (`i64`).
- **Importazione Guidata Multi-Formato (`CSV`, `XLS`, `XLSX`, `PDF`):** Wizard 100% offline in pure-Rust (`calamine` e `lopdf`):
  - Mappatura esplicita **`Colonna Entrate` (`+abs`)** e **`Colonna Uscite` (`-abs`)**.
  - Estrazione dei soli movimenti da estratti conto **PDF** testuali (escludendo intestazioni, piè di pagina e saldi riepilogativi).
  - **Filtro periodo** in anteprima (`Mensile` / `Trimestrale` / `Semestrale` / `Annuale` / `Personalizzato`).
  - Supporto date seriali Excel, anni a 2 cifre (`DD/MM/YY`, `MM/DD/YY`, `DD.MM.YY`) e skip silenzioso delle righe vuote.
- **Budget, Ricorrenze e Report:** Movimenti ricorrenti con preservazione del giorno di ancoraggio, budget per categoria, grafici di cashflow e stampa multipiattaforma.
- **Backup & Restore Cifrati:** Archivi `.renarbak` completi con verifica di integrità SHA-256.
- **Aggiornamenti Firmati (Opt-in):** Controllati solo su richiesta dell'utente via GitHub Releases e verificati con chiave pubblica **Ed25519** (`latest.json`).

---

## Architettura di Sicurezza

| Livello | Implementazione |
| :--- | :--- |
| **Formato vault e cifratura** | SQLite cifrato at-rest (`MNYV1`), **AES-256-GCM** + **Argon2id** KDF |
| **Gestione chiavi in memoria** | Azzeramento tramite `zeroize`; confronti constant-time via `subtle` |
| **Perimetro di rete** | `offline_local` — CSP `connect-src 'none'`; zero telemetria, zero sync cloud |
| **Hardening file & I/O** | `ensure_unlocked()`, `ensure_regular_file()` (blocco symlink), scritture atomiche |
| **Limiti di sicurezza import** | `MAX_IMPORT_BYTES = 64 MiB`, `MAX_IMPORT_ROWS = 100.000`, `MAX_IMPORT_COLS = 128`, `MAX_PDF_PAGES = 500` |
| **Verifica aggiornamenti** | Firma Minisign **Ed25519** verificata prima di applicare qualsiasi aggiornamento |
| **Supply chain** | `npm audit --omit=dev`, `cargo audit`, GitHub Actions pinnate a SHA-40 |

Per segnalare vulnerabilità o consultare il threat model, vedi [SECURITY.md](SECURITY.md).

---

## Download (Windows e macOS)

Scarica gli installer ufficiali dalla pagina [GitHub Releases](https://github.com/pierok7/renar/releases/latest):

- **Windows (x64):** `.msi` o `.exe` (installer NSIS)
- **macOS (Universal — Apple Silicon e Intel):** `.dmg` (minimo macOS 10.15)

> **Aggiornamento da `v0.2.x`?** La release `v0.3.0` viene pubblicata come mirror ponte anche su `pierok7/renar-releases` per garantire una migrazione trasparente. Dalla `v0.3.0` in poi tutti gli aggiornamenti vengono distribuiti direttamente da `pierok7/renar`.

### Note al Primo Avvio (SmartScreen / Gatekeeper)

Trattandosi di un progetto open source indipendente privo di certificati commerciali a pagamento, il sistema operativo può mostrare un avviso di sviluppatore non verificato:

- **Windows (SmartScreen):** Clicca **Ulteriori informazioni** → **Esegui comunque**.
- **macOS (Gatekeeper):** Sposta **Renar.app** in **Applicazioni**, fai tasto destro → **Apri** → conferma **Apri**.

Scarica sempre gli installer esclusivamente da [github.com/pierok7/renar/releases](https://github.com/pierok7/renar/releases).

---

## Compilazione da Sorgente

### Prerequisiti

- **Node.js** 22+ e `npm`
- **Rust** (toolchain stable) e prerequisiti di sistema Tauri ([documentazione Tauri v2](https://v2.tauri.app/start/prerequisites/))

### Comandi

```bash
# Installa le dipendenze frontend
npm ci

# Controllo tipi, test unitari e build frontend di produzione
npx tsc --noEmit
npx vitest run
npm run build

# Test del crate core Rust (senza librerie GUI)
cargo test --manifest-path src-tauri/Cargo.toml -p renar-core

# Test completi del workspace Rust
cargo test --manifest-path src-tauri/Cargo.toml --workspace

# Build pacchetto desktop
npm run tauri build
```

---

## Decisioni Architetturali (ADR)

Le decisioni tecniche sono documentate in [`docs/ADR/`](docs/ADR/):

- [ADR-001](docs/ADR/ADR-001-architettura-fondativa.md) — Architettura fondativa offline-first
- [ADR-002](docs/ADR/ADR-002-rebrand-renar-golden-ux-e-updater.md) — Rebrand Renar, UX e updater firmato
- [ADR-003](docs/ADR/ADR-003-stampa-multipiattaforma.md) — Stampa multipiattaforma
- [ADR-004](docs/ADR/ADR-004-integrita-contabile-multivaluta-e-giroconti.md) — Integrità contabile, multi-valuta e giroconti
- [ADR-005](docs/ADR/ADR-005-hardening-io-transazionalita-ricorrenze-v3-e-supply-chain.md) — Hardening I/O, transazionalità, ricorrenze v3 e supply chain
- [ADR-006](docs/ADR/ADR-006-modularizzazione-core-frontend-e-ottimizzazione-asset.md) — Estrazione `renar-core`, modularizzazione e ottimizzazione asset
- [ADR-007](docs/ADR/ADR-007-transizione-opensource-repo-unico.md) — Transizione open source (`GPL-3.0-only`) e consolidamento in repository unico
- [ADR-008](docs/ADR/ADR-008-importazione-guidata-multiformato-entrate-uscite.md) — Importazione guidata multi-formato (`CSV`/`XLS`/`XLSX`/`PDF`) con Entrate/Uscite

---

## Contributi e Licenza

I contributi sono benvenuti! Leggi [CONTRIBUTING.md](CONTRIBUTING.md) prima di aprire una Pull Request.

Renar è software libero e open source distribuito con licenza **GNU General Public License v3.0 only (`GPL-3.0-only`)**. Vedi [LICENSE](LICENSE) per il testo integrale.
