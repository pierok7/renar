# ADR-002: Rebrand a Renar, Brand aqproject, Specifiche Golden (Registro/Stampa/Export) e Strategia Updater Ed25519

- **Stato:** Approvato dall'utente (pronto per pianificazione `money-pmo` e implementazione `money-team-leader`)
- **Data:** 2026-12-07
- **Autore:** `money-architect`
- **Dipende da:** `ADR-001` (`v0.1.0 HARDENED`)

---

## 1. Contesto e Problema
A seguito del primo test sul campo (`v0.1.0`) e del feedback raccolto da Giuseppe (`Registro movimenti.md`), emergono tre esigenze strutturali per evolvere il prodotto verso `v0.2.0`:
1. **Rebrand legale e identità visiva:** il nome *Money* è un marchio registrato; il prodotto va rinominato in **Renar** (con nuova icona dedicata, logo **aqproject** e riferimenti copyright/`info@aqproject.it`).
2. **Parità "Golden Standard" Microsoft Money (Stampa, Export, Strumenti):** Giuseppe ha segnalato 6 miglioramenti operativi chiave su stampa del registro movimenti, stampa dei report, esportazione selettiva, valuta per conto e calcolatrice integrata.
3. **Strategia di Upgrade post-installazione:** è necessario aggiornare l'app installata su Windows/macOS senza compromettere i vincoli di sicurezza (`offline_local`, zero telemetria, protezione dei dati finanziari) e senza esporre il codice sorgente proprietario.

---

## 2. Opzioni Valutate e Alternative Scartate

### 2.1 Strategia Updater & Distribuzione Binari
| Opzione | Descrizione | Pro | Contro / Esito |
| :--- | :--- | :--- | :--- |
| **Opzione 1 (Scelta): Repo Sorgente Privato + Repo Releases Pubblico + `tauri-plugin-updater` (Ed25519, trigger manuale)** | Il codice sorgente resta in un repository GitHub **privato** (`renar`). La CI/CD (`.github/workflows/build.yml`) compila, firma con chiave privata **Ed25519** (in GitHub Secrets) e pubblica solo i binari firmati + `latest.json` su un repository GitHub **pubblico** dedicato (`renar-releases`, senza codice sorgente). | Codice sorgente protetto; download gratuito via HTTPS; verifica crittografica Ed25519 obbligatoria; zero traffico automatico all'avvio (solo su click esplicito dell'utente). | Richiede installazione manuale **una tantum** di `Renar 0.2.0` per sostituire `Money 0.1.0`; dalla `0.2.0` in poi upgrade in-app. **SCELTA.** |
| **Opzione 2: Repository Unico Pubblico** | Tutto il codice e le release su un singolo repo pubblico. | Configurazione più semplice (un solo repo). | Espone il codice sorgente proprietario di `aqproject`. **SCARTATA.** |
| **Opzione 3: Aggiornamento 100% manuale senza updater** | Nessuna capacità di rete nell'app; l'utente scarica manualmente ogni nuovo `.exe`/`.dmg`. | Isolamento rete assoluto (`network_exposure: "none"`). | Esperienza di aggiornamento scomoda per l'utente finale. **SCARTATA.** |
| **Opzione 4: Auto-download custom senza firma crittografica** | L'app scarica un `.exe` da un server senza verifica Ed25519. | — | Rischio supply-chain / MITM inaccettabile per un'app finanziaria. **SCARTATA.** |

### 2.2 Rebrand & Compatibilità File (`Money` -> `Renar`)
- **Identificativo app:** `it.aqproject.money` -> `it.aqproject.renar`, `productName: "Renar"`, `title: "Renar"`.
- **Estensioni file:** introduzione di `.renarvault` e `.renarbak` come estensioni predefinite, **mantenendo la piena retrocompatibilità in lettura** con i file `.moneyvault` e `.moneybak` creati con la `v0.1.0` (nessuna perdita di dati per Giuseppe).

---

## 3. Specifiche Architetturali e Funzionali (v0.2.0)

### 3.1 Rebrand, Icona Renar, Logo `aqproject` e Copyright
- **Icona App Renar:** generazione di una nuova icona dedicata (`icon.ico`, `icon.icns`, PNG multi-risoluzione in `src-tauri/icons/`) e logo vettoriale/PNG locale in `src/assets/`.
- **Brand `aqproject` & Copyright (100% offline, zero link esterni automatici):**
  - Schermata di sblocco (`VaultScreen.tsx`) e footer sidebar (`App.tsx`): badge discreto con logo `aqproject` e dicitura `Renar • © 2026 aqproject`.
  - Nuova scheda/sezione **"Informazioni su Renar"** in `Strumenti & Backup` (`ToolsView.tsx`) con logo `aqproject`, versione corrente, nota copyright (`© 2026 aqproject — Tutti i diritti riservati`) e contatto `info@aqproject.it`.

### 3.2 Parità Golden Microsoft Money (Osservazioni Giuseppe)
1. **Stampa Registro Movimenti pulita e configurabile (`LedgerView.tsx` + `@media print`):**
   - Nascondere completamente sidebar, header di navigazione e pulsanti d'azione durante la stampa.
   - Modale **"Opzioni di Stampa"** con:
     - **Selezione Conto:** singolo conto specifico (es. Conto X, Conto Y) oppure *Tutti i conti*.
     - **Selezione Colonne:** checkbox per scegliere quali colonne stampare (`Data`, `Conto`, `Beneficiario`, `Categoria`, `Stato`, `Importo`, `Rimanenza`), con preset rapido (*Completo* / *Essenziale*).
     - **Intestazione & Stile:** titolo personalizzabile, numero/IBAN del conto, e **griglia tabellare nitida** in stampa.
2. **Stampa Report pulita (`ReportsView.tsx` + `@media print`):**
   - Stampa dedicata dei report (titolo, periodo selezionato, grafici SVG e tabelle riepilogative) senza interfaccia laterale né controlli UI.
3. **Esportazione Selettiva in `Strumenti & Backup` (`ToolsView.tsx` + backend Rust `rust_xlsxwriter` / `csv`):**
   - Scelta del **conto** da esportare (singolo conto o tutti i conti) e selezione delle **colonne** (`Data`, `Conto`, `Beneficiario/Descrizione`, `Categoria`, `Stato`, `Importo`, `Rimanenza`) sia per `.xlsx` che per `.csv` (mantenendo la protezione anti-CSV Formula Injection).
4. **Valuta per singolo conto:**
   - Aggiunta campo `currency` (default `'EUR'`, selezionabile tra `EUR`, `USD`, `GBP`, `CHF`, ecc.) e `account_number` (opzionale, per numero conto/IBAN in stampa) nella tabella `accounts` via **migrazione SQLite additiva retrocompatibile** (`ALTER TABLE` condizionale su `PRAGMA table_info` + `schema_version`).
   - Formattazione importi coerente con la valuta del conto (100% offline, senza tassi di cambio remoti).
5. **Calcolatrice integrata (`ToolsView.tsx`):**
   - Calcolatrice desktop 100% React offline accessibile da `Strumenti & Backup` (con copia rapida del risultato negli appunti).

### 3.3 Sicurezza Updater (`tauri-plugin-updater`)
- **CSP invariata per la WebView:** `connect-src 'none'` resta attivo nel frontend; la WebView non può effettuare chiamate HTTP dirette.
- **Canale isolato in Rust:** solo `tauri-plugin-updater` dal backend Rust contatta esclusivamente l'endpoint HTTPS configurato (`https://github.com/<owner>/renar-releases/releases/latest/download/latest.json`).
- **Trigger manuale:** nessun controllo automatico all'avvio o in background; il controllo avviene solo quando l'utente clicca **"Controlla aggiornamenti"** in `Strumenti & Backup`.
- **Verifica firma Ed25519:** la chiave pubblica è compilata nel binario (`tauri.conf.json`); la chiave privata `TAURI_SIGNING_PRIVATE_KEY` risiede esclusivamente nei GitHub Secrets del repo privato.
- **Note di sicurezza per il modello dati:** i vault locali (`.renarvault`/`.moneyvault`) risiedono fuori dalla directory di installazione e restano cifrati e intatti durante l'aggiornamento.

---

## 4. Impatti su Sicurezza, Dati, Backup/Restore e Packaging
- **Sicurezza & Rete:** passaggio controllato da `network_exposure: "none"` puro a *"offline-first con updater manuale firmato Ed25519"* (zero telemetria, zero analytics, WebView con `connect-src 'none'`). Aggiornare `project.config.json` di conseguenza.
- **Dati & Cifratura:** nessuna modifica all'algoritmo Argon2id + AES-256-GCM. Migrazione additiva sicura in SQLite per `accounts.currency` e `accounts.account_number`.
- **Backup & Restore:** invariato l'integrità `.renarbak` / `.moneybak` con verifica SHA-256 e rollback atomico.
- **Packaging & CI/CD:** aggiornamento `.github/workflows/build.yml` con `tauri-apps/tauri-action` per build firmata Windows (`.exe`/`.msi`) + macOS (`.dmg`/`.app`) e pubblicazione automatica sul repository pubblico `renar-releases`.

---

## 5. File Coinvolti (Stima per Pianificazione)
- **Configurazione & CI:** `project.config.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, `src-tauri/capabilities/default.json`, `package.json`, `index.html`, `.github/workflows/build.yml`
- **Asset & Icone:** `src-tauri/icons/*`, `src/assets/` (logo Renar e logo aqproject)
- **Backend Rust:** `src-tauri/src/` (migrazione `accounts`, export selettivo `.xlsx`/`.csv`, supporto estensioni `.renarvault`/`.renarbak` + `.moneyvault`/`.moneybak`, comando/plugin updater)
- **Frontend React/TS:** `src/types/money.ts` (o `renar.ts`), `src/utils/format.ts`, `src/App.tsx`, `src/components/VaultScreen.tsx`, `src/components/AccountsView.tsx`, `src/components/LedgerView.tsx`, `src/components/ReportsView.tsx`, `src/components/ToolsView.tsx`, `src/index.css` (`@media print`)

---

## 6. Criteri di Verifica Deterministici (QA Gate)
1. **Compilazione & Test:** `npx tsc --noEmit`, `npx vitest run`, `cargo test` tutti verdi senza errori o warning critici.
2. **Retrocompatibilità Vault:** apertura, lettura, modifica e salvataggio di un vault `.moneyvault` creato con `v0.1.0` dentro `Renar v0.2.0` senza perdita di dati, con migrazione automatica di `currency = 'EUR'` e `account_number = ''`.
3. **Verifica Stampa & Export:** verifica manuale/visiva della stampa `@media print` (assenza sidebar/pulsanti, griglia visibile, filtro singolo conto/tutti i conti, colonne selezionabili, titolo e numero conto) ed export `.xlsx`/`.csv` con filtro conto e colonne.
4. **Verifica Sicurezza Updater:**
   - CSP `connect-src 'none'` confermata in `tauri.conf.json`.
   - Zero chiamate di rete all'avvio o durante l'uso normale dell'app.
   - Verifica presenza chiave pubblica Ed25519 in `tauri.conf.json` e assenza della chiave privata dal repository.
