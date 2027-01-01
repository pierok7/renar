# ADR-006: Estrazione Crate `renar-core`, Modularizzazione Backend/Frontend e Ottimizzazione Asset

- **Stato:** Approvato / Implementato
- **Data:** 2026-12-29
- **Autore:** `money-architect`
- **Dipende da:** `ADR-001`, `ADR-002`, `ADR-004`, `ADR-005`
- **Finding Audit collegati:** `BASSO-5` (versioni dinamiche e bonifica percorsi locali), `BASSO-6` (asset SVG sovradimensionati), `BASSO-8` (edge case calcolatrice), `BASSO-10` (file monolitici e lacune test)

---

## 1. Contesto e Problema

Il Super Audit e l'ambiente di sviluppo Linux headless evidenziano quattro limiti strutturali:
1. **Impossibilità di eseguire `cargo test` su Linux senza librerie GUI:** `src-tauri/Cargo.toml` è un singolo crate legato a `tauri` (che richiede `pkg-config` e `libwebkit2gtk-4.1-dev`), impedendo di verificare nativamente la logica Rust (`crypto`, `db`, `io_ops`, `error`) su host Linux headless.
2. **File monolitici e duplicazione (`BASSO-10`):**
   - `src-tauri/src/db.rs` (1.909 righe), `src-tauri/src/io_ops.rs` (1.312 righe, con duplicazione in `compute_running_balances`).
   - `src/components/ToolsView.tsx` (1.138 righe), `src/components/LedgerView.tsx` (718 righe), `src/components/ReportsView.tsx` (608 righe), `src/index.css` (1.018 righe).
3. **Asset grafici sovradimensionati (`BASSO-6`):** i 5 file in `src/assets/` pesano ~2,37 MB totali perché incorporano raster base64 dentro file `.svg`:
   - `renar-icon.svg` (748 KB, usato in `App.tsx`)
   - `aqproject-logo-dark.svg` (585 KB, usato in `App.tsx`)
   - `aqproject-logo-light.svg` (554 KB, usato in `ToolsView.tsx`, `VaultScreen.tsx`)
   - `renar-logo-light.svg` (327 KB, usato in `ToolsView.tsx`, `VaultScreen.tsx`)
   - `renar-logo-dark.svg` (155 KB, **non utilizzato**)
4. **Versioni hardcoded e percorsi locali (`BASSO-5`):**
   - `src-tauri/src/commands.rs:49`: `"Renar v0.2.0 (offline_local)"`
   - `src/components/ToolsView.tsx:363,1103`: `"0.2.1"` hardcoded
   - `src/components/VaultScreen.tsx:416`: `"Renar v0.2.1"` hardcoded
   - Link/percorsi locali Windows assoluti in `docs/ADR/ADR-002-rebrand-renar-golden-ux-e-updater.md` e `README_TECNICO_MONEY.md`.

---

## 2. Opzioni Valutate e Alternative Scartate

| Area | Opzione scartata | Opzione scelta | Motivazione |
| :--- | :--- | :--- | :--- |
| **Test Rust su Linux** | Installare l'intero stack `libwebkit2gtk-4.1-dev` sull'host | Estrarre crate puro Rust `src-tauri/renar-core` in Cargo workspace `[".", "renar-core"]` | Test veloci, zero dipendenze GUI, netta separazione dominio ↔ shell Tauri |
| **Posizione `Cargo.lock`** | Spostare workspace alla root del repo | Tenere il workspace in `src-tauri/Cargo.toml` con `members = [".", "renar-core"]` | Preserva `src-tauri/Cargo.lock`, gli script CI e `swatinem/rust-cache@v2` |
| **Asset `src/assets/`** | Lasciare pseudo-SVG con base64 embedded | Convertire i 4 asset usati in PNG/WebP ottimizzati (riduzione >85%) ed eliminare `renar-logo-dark.svg` | Riduce drasticamente bundle e tempi di caricamento WebView |

---

## 3. Decisione Architetturale Dettagliata

### 3.1 Workspace Cargo ed Estrazione `src-tauri/renar-core`
1. Configurare `src-tauri/Cargo.toml` come workspace mantenendo `src-tauri/Cargo.lock` nella posizione originale:
   ```toml
   [workspace]
   members = [".", "renar-core"]
   resolver = "2"
   ```
2. Spostare le dipendenze pure (no `tauri`, no `tauri-plugin-updater`, no `rfd`) in `src-tauri/renar-core/Cargo.toml` (`serde`, `serde_json`, `rusqlite`, `argon2`, `aes-gcm`, `rand`, `sha2`, `zeroize`, `subtle`, `rust_xlsxwriter`, `csv`, `chrono`).
3. Nel crate principale `src-tauri` (`money_lib`), dipendere da `renar-core = { path = "renar-core" }` e riesportare:
   ```rust
   pub use renar_core::{crypto, db, error, io_ops};
   ```
   mantenendo invariati gli import interni di `commands.rs` e `lib.rs`.
4. **Esecuzione test:**
   - Su Linux headless: `cargo test --manifest-path src-tauri/Cargo.toml -p renar-core` (100% degli unit test di dominio).
   - Su CI Windows/macOS: `cargo test --manifest-path src-tauri/Cargo.toml --workspace`.

### 3.2 Split Modulare Backend (`renar-core/src/`)
- `renar-core/src/lib.rs` (esporta `crypto`, `db`, `error`, `io_ops`)
- `renar-core/src/error.rs` (`MoneyError`, `MoneyResult`)
- `renar-core/src/crypto.rs` (`AppState` `Arc`-backed con metodi `with_session_read` / `with_session_write`, KDF, AES-256-GCM, `atomic_write_bytes`, backoff)
- `renar-core/src/db/`:
  - `mod.rs` (tipi condivisi e re-export pubblici)
  - `schema.rs` (DDL, migrazioni additive v1 → v2 → v3)
  - `accounts.rs` (`create_account`, `update_account`, `delete_account`, `get_account`, `list_accounts`)
  - `transactions.rs` (`list_transactions`, `create_transaction`, `create_transfer`, `update_transaction`, `delete_transaction`)
  - `recurring.rs` (`RecurringRule`, `advance_date` con `anchor_day`, `execute_recurring_rule`, CRUD)
  - `budgets.rs` (`Budget`, `upsert_budget`, `get_budget_status`, `Category`)
  - `reports.rs` (`get_accounts_summary`, `get_monthly_cashflow`, `get_expenses_by_category`, `get_balance_history`)
- `renar-core/src/io_ops/`:
  - `mod.rs` (tipi comuni + helper unico `compute_running_balances` eliminando la duplicazione)
  - `backup.rs` (backup/restore `.renarbak`/`.moneybak` con verifica SHA-256)
  - `csv_ops.rs` (`sanitize_csv_cell`, `export_csv`, `preview_csv_import`, `import_csv`, `parse_amount_to_cents`)
  - `xlsx_ops.rs` (`export_xlsx` in buffer RAM con `rust_xlsxwriter`)

### 3.3 Split Modulare Frontend (`src/`)
- **`src/components/tools/`:** scomporre `ToolsView.tsx` in sezioni dedicate (Backup/Restore, Export/Import CSV/XLSX, Cambio Password, Calcolatrice con fix edge case `BASSO-8`, Aggiornamenti/Info), mantenendo `ToolsView.tsx` come contenitore leggero di coordinamento.
- **`src/components/LedgerView.tsx` & `ReportsView.tsx`:** estrarre helper puri e sottocomponenti (es. modale stampa, barra filtri, tabella riepilogo multi-valuta).
- **`src/styles/`:** suddividere `src/index.css` in moduli coerenti (`tokens.css`, `layout.css`, `components.css`, `print.css`, ecc.) importati ordinatamente da `src/index.css`.

### 3.4 Ottimizzazione Asset (`BASSO-6`)
1. Convertire i 4 asset effettivamente utilizzati in **PNG/WebP ottimizzati** con obiettivo riduzione **>85%** rispetto ai 2,37 MB attuali:
   - `renar-icon` (dimensionato per header/favicon UI)
   - `renar-logo-light`
   - `aqproject-logo-dark`
   - `aqproject-logo-light`
2. Rimuovere l'asset inutilizzato `src/assets/renar-logo-dark.svg`.
3. Aggiornare gli import statici in `src/App.tsx`, `src/components/ToolsView.tsx` (o sottocomponente Info) e `src/components/VaultScreen.tsx`.

### 3.5 Versioni Dinamiche e Bonifica Documentale (`BASSO-5`)
1. Backend (`src-tauri/src/commands.rs`):
   ```rust
   #[tauri::command]
   pub fn app_info() -> &'static str {
       concat!("Renar v", env!("CARGO_PKG_VERSION"), " (offline_local)")
   }
   ```
2. Frontend: leggere dinamicamente la versione da `package.json` (o costante centralizzata `APP_VERSION` importata da `package.json` / esposta via `vite.config.ts`) e sostituire tutte le stringhe hardcoded `"0.2.0"` / `"0.2.1"` in `ToolsView.tsx` e `VaultScreen.tsx`.
3. Bonificare i percorsi locali Windows assoluti in `docs/ADR/ADR-002-rebrand-renar-golden-ux-e-updater.md` e `README_TECNICO_MONEY.md` (aggiornando in quest'ultimo anche `rusqlite 0.43` e `pierok7/renar-releases`).

---

## 4. Impatti su Sicurezza, Dati, Cifratura, Backup/Restore e Packaging

- **Sicurezza & Rete:** invariato il perimetro `offline_local`. La separazione di `renar-core` riduce la superficie di codice che tocca le API Tauri privilegiate.
- **Dati & Cifratura:** refactor puramente strutturale; zero cambiamenti al formato vault `MNYV1` o alle API di cifratura.
- **Backup & Restore:** nessun impatto sul formato `.renarbak` / `.moneybak`.
- **Packaging:** `tauri build` e `src-tauri/Cargo.lock` restano ancorati a `src-tauri/`; `swatinem/rust-cache` continua a funzionare con `workspaces: src-tauri`.

---

## 5. File Coinvolti

- `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/lib.rs`, `src-tauri/src/commands.rs`
- Nuovo crate `src-tauri/renar-core/` (`Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/crypto.rs`, `src/db/*.rs`, `src/io_ops/*.rs`)
- `.github/workflows/build.yml` (step test `--workspace`)
- `src/assets/*`, `src/App.tsx`, `src/components/VaultScreen.tsx`, `src/components/ToolsView.tsx` -> `src/components/tools/*`
- `src/components/LedgerView.tsx`, `src/components/ReportsView.tsx`
- `src/index.css` -> `src/styles/*.css`
- `docs/ADR/ADR-002-rebrand-renar-golden-ux-e-updater.md`, `README_TECNICO_MONEY.md`

---

## 6. Criteri di Verifica Deterministici

1. `cargo test --manifest-path src-tauri/Cargo.toml -p renar-core` esegue ed è `PASS` nativamente su Linux headless includendo i nuovi test unitari su `ADR-004` e `ADR-005`.
2. In CI Windows/macOS, `cargo test --manifest-path src-tauri/Cargo.toml --workspace` è `PASS`.
3. `src/assets/` non contiene `renar-logo-dark.svg` e la dimensione totale dei 4 asset ottimizzati è ridotta di **>85%** rispetto a 2,37 MB.
4. `app_info()` restituisce dinamicamente `"Renar v<version> (offline_local)"`; nessuna occorrenza hardcoded di `"0.2.0"` / `"0.2.1"` resta in `commands.rs`, `ToolsView.tsx`, `VaultScreen.tsx`.
5. Nessun percorso assoluto locale utente in `docs/ADR/ADR-002-*.md` e `README_TECNICO_MONEY.md`.
6. `npx tsc --noEmit`, `npx vitest run` e `npm run build` tutti verdi senza warning bloccanti.
