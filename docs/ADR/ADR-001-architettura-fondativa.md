# ADR-001: Architettura Fondativa, Packaging, Sicurezza e Analisi Alternative (Money)

- **Stato:** Approvato (Utente — avvio sviluppo custom)
- **Data:** 2026-12-07
- **Autore:** `money-architect`

---

## 1. Contesto e Problema
Il progetto **Money** nasce per realizzare un'applicazione personale per la gestione di dati finanziari sensibili (`sensitive_financial`) ispirata a *Microsoft Money 2000 Professional*, con i seguenti vincoli non negoziabili:
- **100% Offline (`offline_local`):** zero rete, zero telemetria, nessuna chiamata verso server esterni.
- **Cifratura at-rest obbligatoria:** i dati su disco devono essere cifrati.
- **Backup & Restore locale:** esportazione/ripristino verificabili e sicuri.
- **Portabilità multi-piattaforma:** supporto per **macOS (Apple)** oltre che **Windows**, con possibilità di esportazione in **Excel (`.xlsx`) / CSV**.

Prima di avviare lo sviluppo custom, è stato richiesto di verificare se esistano già soluzioni gratuite, open-source e 100% offline che coprano il caso d'uso senza reinventare la ruota.

---

## 2. Analisi Alternative Esistenti (Reuse vs Build)

| Software | Piattaforme | Offline 100% | Cifratura DB | Similitudine MS Money 2000 | Note |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Money Manager Ex (MMEX)** | Windows, macOS, Linux | Sì | Sì (`.mmb` cifrato) | **Alta** (registro conti, categorie, budget, titoli, ricorrenze) | Gratuito, open-source, leggero, import/export CSV/QIF. |
| **HomeBank** | Windows, macOS, Linux | Sì | Opzionale (file locale) | **Media-Alta** (importa direttamente QIF/OFX da MS Money) | Gratuito, open-source, molto semplice e veloce. |
| **GnuCash** | Windows, macOS, Linux | Sì | No nativa (XML/SQLite) | **Media** (contabilità a partita doppia completa) | Molto potente per investimenti/prestiti, curva più ripida. |
| **Actual Budget** | Windows, macOS, Linux | Sì (local-first) | Opzionale (E2E) | **Bassa** (UI moderna stile YNAB a buste) | Gratuito, open-source (MIT), ottimo se si preferisce il budgeting moderno. |

**Valutazione:** Se l'obiettivo è *usare subito* un sostituto gratuito di Microsoft Money 2000 su Mac e Windows, **Money Manager Ex** o **HomeBank** coprono già il 90%+ delle esigenze senza scrivere codice. Se invece si vuole procedere con un'app custom su misura (es. UX specifica, cifratura AES-256-GCM nativa, export Excel diretto), si applica l'architettura definita di seguito.

---

## 3. Confronto Opzioni di Architettura e Packaging

| Opzione | Pro | Contro | Idoneità Mac + Windows |
| :--- | :--- | :--- | :--- |
| **A. App Desktop Nativa (Tauri v2 + Rust/SQLite)** | Binario leggero, zero porte di rete aperte, UI web moderna, packaging nativo `.exe`/`.msi` (Win) e `.dmg`/`.app` (Mac). | Richiede toolchain Rust + Node per la build; firma codice macOS (Gatekeeper) per distribuzione esterna. | **Ottima** |
| **B. Portable `.exe` / `.app` (Python/PyInstaller o Electron)** | Facile da avviare senza installazione. | Electron produce pacchetti pesanti (>150 MB); PyInstaller richiede build separate per Win e Mac e ha falsi positivi antivirus su `.exe`. | **Media** |
| **C. WebApp Locale (`127.0.0.1` + Browser)** | Sviluppo rapido, UI cross-platform identica, nessuna firma `.app`/`.exe` necessaria. | Apre una porta locale su `127.0.0.1`; richiede avvio processo/terminale o launcher; UX meno "app desktop" per utenti non tecnici. | **Buona** (se gestita con launcher) |

### Decisione Architetturale Raccomandata (Approvata)
- **Opzione scelta:** **Opzione A — App Desktop Nativa con Tauri v2** (frontend React/TypeScript + backend Rust).
- **Motivazione:** Garantisce **zero porte di rete aperte**, distribuzione nativa su **macOS (`.dmg`/`.app`) e Windows (`.exe`/`.msi`)**, dimensioni ridotte (~10-15 MB) e accesso diretto alle primitive crittografiche native.
- **Strategia Build Windows + macOS:** Codebase unico. La build Windows viene generata localmente; la build macOS (`.app`/`.dmg`) viene generata su runner macOS (es. GitHub Actions). Per uso iniziale tra amici non serve Apple Developer Account (primo avvio su Mac con *Click destro -> Apri* per Gatekeeper); per eventuale distribuzione pubblica futura si aggiungerà firma/notarizzazione Apple (\$99/anno) e code-signing Windows.
- **Alternativa di ripiego:** Se si vuole evitare Rust per velocità di prototipazione, **Opzione C (WebApp locale su `127.0.0.1` con bind esclusivo loopback e token di sessione per-avvio)** resta conforme ai vincoli di sicurezza.

---

## 3.1 Perimetro Funzionale v1.0 (Parità Microsoft Money + Import CSV)
1. **Gestione Conti:** Correnti, Carte di credito/debito, Contanti, Risparmio/Depositi, Investimenti (saldo iniziale, valuta, riconciliazione).
2. **Registro Movimenti:** Entrate, Uscite, Giroconti tra conti, Beneficiario, Categoria/Sottocategoria, Note, Stato (`da verificare`, `verificato`, `riconciliato`), ricerca e filtri rapidi.
3. **Scadenzario & Ricorrenze:** Movimenti periodici (stipendio, bollette, rate, abbonamenti) con promemoria e registrazione manuale/assistita.
4. **Budget & Categorie:** Categorie gerarchiche personalizzabili e budget mensile/annuale (previsto vs speso).
5. **Report & Grafici:** Entrate vs Uscite, Spese per Categoria, Andamento saldo nel tempo.
6. **Import & Export:**
   - **Import CSV guidato (v1.0):** mapping colonne (data, beneficiario/descrizione, importo), anteprima e deduplicazione locale (100% offline). *OFX/QIF previsto per v1.1.*
   - **Export Excel (`.xlsx`) e CSV** su richiesta esplicita dell'utente.

---

## 4. Modello Dati (Core)
Database locale **SQLite** con schema relazionale minimo:
1. `accounts`: `id`, `name`, `type` (checking, savings, credit_card, cash, investment), `currency`, `initial_balance`, `created_at`
2. `categories`: `id`, `name`, `parent_id`, `kind` (income, expense, transfer)
3. `transactions`: `id`, `account_id`, `category_id`, `amount_cents` (intero, mai float per evitare errori di arrotondamento), `date`, `payee`, `notes`, `is_reconciled`, `transfer_peer_id`
4. `recurring_rules`: `id`, `template_tx_json`, `frequency` (monthly, weekly, yearly), `next_due_date`
5. `app_meta`: `schema_version`, `kdf_salt`, `kdf_params`, `canary_encrypted` (per verifica password master)

---

## 5. Strategia di Cifratura At-Rest
- **Derivazione chiave (KDF):** `Argon2id` (parametri OWASP: memoria ≥ 64 MiB, iterazioni ≥ 3, parallelismo 1) dalla Master Password utente + salt casuale a 16 byte salvato in `app_meta` / header file.
- **Cifratura DB:**
  - **SQLCipher** (AES-256-CBC con HMAC-SHA512 per pagina) oppure **file vault cifrato con AES-256-GCM** (caricato in memoria/SQLite in-memory e salvato atomicamente su disco tramite write-temp + rename).
- **Sicurezza in memoria:** La chiave derivata non viene mai scritta su disco né nei log; zeroizzazione alla chiusura/blocco app; auto-lock dopo inattività.

---

## 6. Strategia Backup, Restore ed Export Excel
- **Backup locale cifrato (`.moneybak`):** Copia atomica del database cifrato + checksum SHA-256 verificato prima del salvataggio.
- **Restore con Rollback:** Prima di sovrascrivere il DB attivo, viene creato uno snapshot temporaneo di sicurezza (`pre-restore.bak`); in caso di errore o password errata, ripristino automatico.
- **Export Excel (`.xlsx`) / CSV:** Esportazione esplicita su richiesta dell'utente (con avviso chiaro che il file `.xlsx`/`.csv` esportato non è cifrato salvo protezione esterna).

---

## 7. Piano di Test e Criteri di Verifica Deterministici
1. **Test Crittografia & Integrità:**
   - Verifica che il file DB su disco non contenga stringhe in chiaro (`strings` / ispezione binaria).
   - Verifica che una password errata fallisca il controllo `canary` senza corrompere il DB.
2. **Test Contabili:**
   - Somma algebrica in centesimi (`amount_cents`) invariante per trasferimenti tra conti.
3. **Test Backup & Restore:**
   - Ciclo completo: crea transazioni -> export backup `.moneybak` -> modifica/cancella dati -> restore backup -> verifica hash e saldo identici.
4. **Test Isolamento Rete:**
   - Verifica statica assenza di chiamate HTTP/fetch/telemetria nel codice e verifica runtime con monitoraggio connessioni in uscita = 0.
