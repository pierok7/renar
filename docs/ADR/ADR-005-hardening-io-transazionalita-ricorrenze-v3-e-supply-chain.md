# ADR-005: Hardening I/O, Transazionalità, Ricorrenze Schema v3, Supply Chain e Risk Acceptance

- **Stato:** Approvato / Implementato
- **Data:** 2026-12-29
- **Autore:** `money-architect`
- **Dipende da:** `ADR-001`, `ADR-002`, `ADR-004`
- **Finding Audit collegati:** `MEDIO-1..7`, `MEDIO-10..12`, `BASSO-1..4`, `BASSO-7`, `BASSO-9`

---

## 1. Contesto e Problema

Il Super Audit ha individuato una serie di vulnerabilità e fragilità operative di severità media e bassa che riguardano:
- **Sicurezza file e TOCTOU (`MEDIO-1`, `BASSO-1`):** `crypto::atomic_write_bytes` applica `0o600` solo *dopo* aver scritto e chiuso il file `.tmp` e non rimuove `.tmp` in caso di errore in `write_all`/`sync_all`; `export_csv`/`export_xlsx` scrivono direttamente su disco; `preview_csv_import` non richiede vault sbloccato; i controlli usano `fs::metadata` (che segue symlink) senza verificare `is_file()`.
- **Injection & validazione input (`MEDIO-2`, `MEDIO-10`, `BASSO-2`, `BASSO-7`):** `export_xlsx` non sanitizza le stringhe con `sanitize_csv_cell` e `currency` non è validata `^[A-Z]{3}$`; `parse_amount_to_cents` accetta input sporchi; deduplica CSV aggressiva intra-file; aritmetica `i64` non protetta e stringhe senza limite; `validate_date` accetta date non zero-padded; `LIKE` senza escape wildcard; delimitatore CSV non controllato ASCII.
- **Supply chain (`MEDIO-3`, `MEDIO-4`):** GitHub Actions in `.github/workflows/build.yml` referenziate per tag mutabile (`@v4`, `@v0`, `@v2`, `@stable`) con commenti residui `aqproject/renar-releases` invece di `pierok7/renar-releases`; advisory `npm audit` su `devDependencies` (`vite`/`vitest`).
- **Atomicità e correttezza ricorrenze (`MEDIO-5`, `MEDIO-6`):** `execute_recurring_rule` non è eseguita in transazione atomica; `advance_date` perde il giorno target dopo febbraio/mesi brevi (drift permanente 31 -> 28 -> 28).
- **Coerenza memoria↔disco (`MEDIO-7`):** in `with_session_write`, se `crypto::save_session(session)` fallisce dopo `f(&mut session.conn)`, lo stato SQLite in RAM resta mutato mentre il vault su disco resta alla versione precedente.
- **Performance & reattività UI (`MEDIO-11`, `MEDIO-12`):** query N+1 in `get_accounts_summary`; comandi Tauri sincroni sul main thread; timer auto-lock in `src/App.tsx` con side-effect async dentro updater `setState` e re-render ogni secondo.
- **Auth locale (`BASSO-3`, `BASSO-4`):** backoff assente su `change_password`; lunghezza password misurata in byte UTF-8 anziché caratteri Unicode.
- **Rischi da formalizzare (`ACCEPTED_RISK`):** `BASSO-9` (Authenticode Windows) e `BASSO-4` parte CSP (`style-src 'self' 'unsafe-inline'`).

---

## 2. Opzioni Valutate e Alternative Scartate

| Area | Opzione scartata | Opzione scelta | Motivazione |
| :--- | :--- | :--- | :--- |
| **`atomic_write_bytes` (`MEDIO-1`)** | `chmod 0600` post-chiusura | `OpenOptionsExt::mode(0o600)` alla creazione su `#[cfg(unix)]` + cleanup `.tmp` su ogni errore + serializzazione export in buffer RAM | Elimina la finestra TOCTOU e i file temporanei orfani con dati in chiaro |
| **Rollback RAM (`MEDIO-7`)** | Rileggere/decifrare il vault da disco su errore | Snapshot in RAM tramite `crypto::serialize_connection` prima di `f` e restore tramite `deserialize_connection` su errore | Non richiede di conservare la password né rieseguire Argon2id |
| **Drift ricorrenze (`MEDIO-6`)** | Ricalcolare solo con `NaiveDate` precedente | Migrazione additiva **schema v3** con colonna `anchor_day INTEGER` (1..=31) | Preserva fedelmente la scadenza mensile originale (31 -> 28/29 Feb -> 31 Mar) |
| **Comandi Tauri async (`MEDIO-11`)** | Spostare anche `rfd::FileDialog` in `spawn_blocking` | `Arc<Mutex<...>>` su `AppState` + `spawn_blocking` solo per comandi CPU/IO; `rfd::FileDialog` sul main thread | Compatibilità obbligatoria con AppKit/macOS |

---

## 3. Decisione Architetturale Dettagliata

### 3.1 Scritture Atomiche `0o600` e File Safety (`MEDIO-1`, `BASSO-1`)
1. `crypto::atomic_write_bytes(target_path: &Path, data: &[u8])`:
   - Su `#[cfg(unix)]`, aprire `.tmp` con `std::os::unix::fs::OpenOptionsExt::mode(0o600)` e `.create_new(true)`.
   - Wrappare `write_all(data)` e `sync_all()` in una closure/blocco che, in caso di errore, esegue `let _ = fs::remove_file(&tmp_path);` prima di restituire l'errore.
   - Mantenere `restrict_private_file_permissions` come difesa in profondità in caso di umask/FS particolari e cleanup su errore di `fs::rename`.
2. `io_ops::export_csv` e `io_ops::export_xlsx`:
   - Serializzare interamente in memoria (`Vec<u8>` per CSV, `workbook.save_to_buffer()?` per XLSX con `rust_xlsxwriter`).
   - Scrivere il risultato su disco esclusivamente tramite `crypto::atomic_write_bytes`.
3. `commands::preview_csv_import`:
   - Aggiungere parametro `state: State<'_, AppState>` e verificare che il vault sia sbloccato (`with_session_read` o check `session.is_some()` -> `MoneyError::VaultLocked`).
4. Controlli symlink in `crypto.rs` e `io_ops.rs`:
   - Sostituire `fs::metadata(path)` con `fs::symlink_metadata(path)` e verificare `meta.is_file()` (rifiutando symlink, directory e file speciali) prima di aprire file in lettura.

### 3.2 Sanitizzazione Export e Validazione Input (`MEDIO-2`, `MEDIO-10`, `BASSO-2`, `BASSO-7`)
1. `io_ops::export_xlsx`: applicare `sanitize_csv_cell` a ogni cella stringa derivata da input utente.
2. `currency`: normalizzare in uppercase (`trim().to_ascii_uppercase()`) e validare strettamente `^[A-Z]{3}$` in `create_account`, `update_account` e prima di costruire format string Excel in `export_xlsx`.
3. `io_ops::parse_amount_to_cents`: rifiutare qualsiasi carattere non ammesso (solo cifre, segno opzionale iniziale `+`/`-`, separatori decimali/migliaia coerenti); rigettare stringhe alfabetiche o malformate.
4. Import CSV deduplica: separare il conteggio delle chiavi già presenti nel DB (`HashMap<DedupKey, usize>`) rispetto a eventuali occorrenze duplicate intra-file, evitando scarti errati di movimenti legittimi nello stesso giorno/importo.
5. Aritmetica `i64` e limiti lunghezza (`BASSO-2`): usare `checked_add`/`saturating_add`/`unsigned_abs()` su somme e valori assoluti in `db.rs` e `io_ops.rs`; introdurre limiti massimi ragionevoli sui campi testuali (nome conto, payee, memo, note, categoria).
6. Validazioni strette (`BASSO-7`):
   - `validate_date`: richiedere lunghezza esatta 10 e formato `YYYY-MM-DD` (zero-padded).
   - `list_transactions`: eseguire escape di `\`, `%`, `_` nel pattern di ricerca e usare `ESCAPE '\'` nella query `LIKE`.
   - Delimitatore CSV in `io_ops.rs`: verificare `d.len() == 1 && d.is_ascii()` prima di accedere al byte.

### 3.3 Supply Chain & CI/CD (`MEDIO-3`, `MEDIO-4`)
1. `.github/workflows/build.yml`:
   - Pinnare tutte le GitHub Actions (`actions/checkout`, `actions/setup-node`, `dtolnay/rust-toolchain`, `swatinem/rust-cache`, `taiki-e/install-action`, `tauri-apps/tauri-action`, `actions/upload-artifact`) allo **SHA-40 immutabile** (con tag originale in commento).
   - Correggere i commenti/label residui `aqproject/renar-releases` -> `pierok7/renar-releases`.
2. `package.json` / `package-lock.json`:
   - Eseguire upgrade mirato delle `devDependencies` vulnerabili (`vite`, `vitest`) fino a `npm audit` = **0 vulnerabilità**.

### 3.4 Atomicità Ricorrenze e Migrazione Schema v3 (`MEDIO-5`, `MEDIO-6`)
1. `db::execute_recurring_rule`: eseguire inserimento transazione e avanzamento di `next_due_date` all'interno di `conn.transaction()?`.
2. Migrazione additiva **schema v3** (`pub const CURRENT_SCHEMA_VERSION: &str = "3"`):
   - Aggiungere colonna `anchor_day INTEGER` (vincolo logico `1..=31`) alla tabella `recurring_rules`.
   - Backfill automatico per le regole esistenti derivando il giorno (`%d`) da `next_due_date`.
   - Aggiornare `advance_date` (e le relative struct/input `RecurringRule`, `CreateRecurringRuleInput`, `UpdateRecurringRuleInput`) affinché per cadenze mensili/bimestrali/trimestrali/semestrali/annuali il giorno destinazione sia calcolato come `min(anchor_day, last_day_of_month(target_year, target_month))`.
   - Aggiornare `schema_version` a `"3"` in modo idempotente e retrocompatibile con vault v1 e v2.

### 3.5 Transazionalità Memoria↔Disco (`MEDIO-7`)
In `AppState::with_session_write` (spostato su `AppState` in `crypto.rs`):
1. Acquisire snapshot in RAM prima della mutazione: `let snapshot = crypto::serialize_connection(&mut session.conn)?;`.
2. Eseguire `let result = f(&mut session.conn);`.
3. Se `f` fallisce oppure se `crypto::save_session(session)` fallisce, ripristinare `session.conn = crypto::deserialize_connection(&snapshot)?` (loggando eventuali errori di rollback) prima di propagare l'errore originale.

### 3.6 Performance Backend & Auto-Lock Frontend (`MEDIO-11`, `MEDIO-12`)
1. `db::get_accounts_summary`: sostituire il pattern N+1 con singola query SQL `LEFT JOIN transactions ... GROUP BY a.id`.
2. `crypto::AppState`: usare `Arc<Mutex<Option<VaultSession>>>` e `Arc<Mutex<(u32, Option<Instant>)>>` (mantenendo compatibilità di interfaccia). Spostare i comandi pesanti CPU/IO (Argon2id, export/import, backup/restore) in `async fn` + `tauri::async_runtime::spawn_blocking`. Lasciare le chiamate `rfd::FileDialog` fuori da `spawn_blocking` per compatibilità macOS.
3. `src/App.tsx` (`MEDIO-12`): gestire il countdown di auto-lock con `useRef` per timestamp/timer, evitando side-effect asincroni dentro updater `setState` e aggiornando lo stato React solo al cambio del **minuto** visualizzato (non ogni secondo).

### 3.7 Auth Locale (`BASSO-3`, `BASSO-4`)
1. Applicare `check_unlock_backoff` / `record_unlock_outcome` anche in `crypto::change_password`.
2. In `crypto::create_vault` e `crypto::change_password`, sostituire `password.len() < 8` con `password.chars().count() < 8`.

---

## 4. Formalizzazione `ACCEPTED_RISK`

### 4.1 `BASSO-9` — Installer Windows senza firma Authenticode (`certificateThumbprint: null`)
- **Stato:** `ACCEPTED_RISK`
- **Contesto:** `src-tauri/tauri.conf.json` imposta `"certificateThumbprint": null`. Il primo installer Windows può mostrare un avviso SmartScreen.
- **Motivazione:** app destinata a uso personale/privato; un certificato Authenticode OV/EV comporta costi ricorrenti non giustificati rispetto al profilo di distribuzione.
- **Mitigazioni in essere:** gli aggiornamenti successivi sono protetti dalla firma crittografica **Ed25519** verificata da `tauri-plugin-updater` e distribuiti esclusivamente dal repository controllato `pierok7/renar-releases`.

### 4.2 `BASSO-4` (parte CSP) — `style-src 'self' 'unsafe-inline'` in `src-tauri/tauri.conf.json`
- **Stato:** `ACCEPTED_RISK`
- **Contesto:** la CSP della WebView consente `'unsafe-inline'` solo nella direttiva `style-src`.
- **Motivazione:** necessario per gli stili dinamici inline di React (es. larghezza barre budget/report, badge colore categoria).
- **Mitigazioni in essere:** `script-src 'self'`, `object-src 'none'`, `connect-src 'none'`, `base-uri 'self'`, `form-action 'none'`, `frame-ancestors 'none'`; assenza di `dangerouslySetInnerHTML` e nessuna iniezione di CSS proveniente da sorgenti esterne o non attendibili.

---

## 5. Impatti su Sicurezza, Dati, Cifratura, Backup/Restore e Packaging

- **Sicurezza & Rete:** perimetro `offline_local` rafforzato (pinning SHA-40 CI, eliminazione TOCTOU, sanitizzazione XLSX, blocco symlink, zero vulnerability npm).
- **Dati & Cifratura:** migrazione additiva **v2 → v3** (`recurring_rules.anchor_day`). Algoritmo Argon2id + AES-256-GCM invariato.
- **Backup & Restore:** backup `.renarbak` / `.moneybak` pienamente retrocompatibili; il restore di un vault v1/v2 attiva la migrazione v3 automatica all'apertura.
- **Packaging:**nessuna nuova dipendenza di sistema richiesta; `rfd::FileDialog` resta sul thread UI per piena compatibilità macOS.

---

## 6. File Coinvolti

- `src-tauri/src/crypto.rs` (`atomic_write_bytes`, `AppState` `Arc`, `with_session_write` rollback, `change_password` backoff, `chars().count()`, `symlink_metadata`)
- `src-tauri/src/db.rs` (schema v3 `anchor_day`, `execute_recurring_rule` atomica, `get_accounts_summary` singola query, `validate_date`, `ESCAPE '\'`, `currency` ISO 3 lettere, aritmetica sicura)
- `src-tauri/src/io_ops.rs` (export in buffer + `atomic_write_bytes`, `sanitize_csv_cell` XLSX, `parse_amount_to_cents`, deduplica CSV, `symlink_metadata`, delimitatore ASCII)
- `src-tauri/src/commands.rs` (`preview_csv_import` vault sbloccato, `async fn` + `spawn_blocking`)
- `src/App.tsx` (auto-lock `useRef`)
- `.github/workflows/build.yml` (SHA-40 pinning + `pierok7`)
- `package.json`, `package-lock.json` (upgrade `vite`/`vitest`)

---

## 7. Criteri di Verifica Deterministici

1. **Test Unix `0o600` e cleanup `.tmp` (`MEDIO-1`):** `atomic_write_bytes` produce file `0o600` sin dalla creazione; un errore simulato non lascia file `.tmp`.
2. **Test `export_xlsx` (`MEDIO-2`):** stringhe inizianti con `=`, `+`, `-`, `@` risultano prefissate/sanitizzate; `currency` invalida (es. `"E\"U"`) è rifiutata.
3. **Test schema v3 & ricorrenze (`MEDIO-5`, `MEDIO-6`):** apertura di un vault v2 migra `schema_version` a `"3"` con `anchor_day` popolato; avanzamento mensile da `2026-01-31` produce `2026-02-28` e poi `2026-03-31` (e `2024-02-29` in anno bisestile). Errore simulato durante `execute_recurring_rule` non modifica né transazioni né `next_due_date`.
4. **Test rollback memoria↔disco (`MEDIO-7`):** se `save_session` fallisce, una lettura successiva sullo stesso `AppState` riflette lo stato precedente alla mutazione fallita.
5. **Test validazione input (`MEDIO-10`, `BASSO-1..4`, `BASSO-7`):** `parse_amount_to_cents("abc")` fallisce; `preview_csv_import` a vault bloccato restituisce `VaultLocked`; `validate_date("2026-1-5")` fallisce; ricerca `LIKE` con `%` e `_` esegue match letterale; password di 4 emoji (16 byte, 4 char) viene rifiutata.
6. **CI & Audit (`MEDIO-3`, `MEDIO-4`):** tutte le `uses:` in `.github/workflows/build.yml` usano SHA-40; `npm audit` riporta `0 vulnerabilities`.
