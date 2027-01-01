# ADR-004: Integrità Contabile Multi-Valuta, Giroconti e Eliminazione Conti

- **Stato:** Approvato / Implementato
- **Data:** 2026-12-29
- **Autore:** `money-architect`
- **Dipende da:** `ADR-001`, `ADR-002`
- **Finding Audit collegati:** `ALTO-1` (`[BLOCCANTE]`), `ALTO-2` (`[BLOCCANTE]`), `ALTO-3` (`[BLOCCANTE]`), `BASSO-8` (semantica `status` nei giroconti)

---

## 1. Contesto e Problema

Il Super Audit ha emesso verdetto `FAIL` per tre difetti contabili bloccanti in presenza di conti multi-valuta e giroconti:

1. **`ALTO-1` (Aggregazione cieca multi-valuta):**
   - `db::get_accounts_summary` somma indistintamente `current_balance_cents` di conti con valute diverse nel campo `net_worth_cents: i64`.
   - `db::get_monthly_cashflow`, `db::get_expenses_by_category`, `db::get_budget_status` e `db::get_balance_history` aggregano movimenti di valute eterogenee come se fossero nella stessa unità monetaria.
   - `LedgerView.tsx` calcola un totale unico sui movimenti filtrati anche quando appartengono a conti con valute diverse.
2. **`ALTO-2` (Validazione giroconti e negazione overflow):**
   - `db::create_transfer` non verifica che `from_account.currency == to_account.currency`, permettendo giroconti 1:1 tra valute diverse (es. `100 EUR -> 100 USD`).
   - `db::update_transaction` su transazioni con `transfer_peer_id = Some(peer_id)` non impedisce l'auto-giroconto (`input.account_id == peer_account_id`), non verifica la coerenza di valuta con la gamba collegata ed esegue `-input.amount_cents` senza `checked_neg()` (rischio overflow/panic su `i64::MIN`).
3. **`ALTO-3` (Eliminazione conto con giroconti orfani):**
   - `db::delete_account` rimuove il conto lasciando la gamba superstite sul conto collegato con `transfer_peer_id = NULL`, alterando i report di entrate/uscite (che altrimenti escludono i giroconti).
4. **`BASSO-8` (Semantica `status` giroconti):**
   - La propagazione/indipendenza dello stato di riconciliazione (`Cleared`/`Pending`/`Reconciled`) tra le due gambe di un giroconto non è formalizzata in un ADR.

> **Nota sulle firme reali nel sorgente (ground truth):**
> - In `src-tauri/src/db.rs` il campo aggregato in `AccountsSummaryReport` si chiama **`net_worth_cents`** (non `total_balance_cents`).
> - La funzione report categorie si chiama **`get_expenses_by_category`** (non `get_category_expenses`).
> - Lato frontend i tipi e il client IPC `moneyApi` risiedono in **`src/types/money.ts`** (non esistono `src/types.ts` né `src/api.ts`).

---

## 2. Opzioni Valutate e Alternative Scartate

### 2.1 Multi-valuta (`ALTO-1`)
| Opzione | Pro | Contro | Esito |
| :--- | :--- | :--- | :--- |
| **A. Tabella tassi di cambio scaricati da Internet** | Patrimonio unico convertito | Viola il vincolo `offline_local` (chiamate di rete esterne non ammesse) | Scartata |
| **B. Tabella tassi di cambio manuali** | Patrimonio unico stimato | Complessità UI/schema non richiesta, valore stimato arbitrario | Scartata |
| **C. Segregazione stretta per valuta (`totals_by_currency` + filtro `currency: Option<String>`)** | 100% offline, correttezza contabile esatta, zero stime arbitrarie | Richiede selettore/visualizzazione per valuta quando esistono ≥2 valute | **Scelta** |

### 2.2 Eliminazione conto con giroconti (`ALTO-3`)
| Opzione | Pro | Contro | Esito |
| :--- | :--- | :--- | :--- |
| **A. Cancellazione a cascata anche della gamba sull'altro conto** | Elimina il conto in un click | Rischio elevato di perdita silenziosa di movimenti sull'altro conto e modifica del suo saldo | Scartata |
| **B. Conversione gamba superstite in movimento ordinario (`transfer_peer_id = NULL`)** | Mantiene il saldo dell'altro conto | Altera silenziosamente i report entrate/uscite (comportamento attuale errato) | Scartata |
| **C. Blocco esplicito con `MoneyError::Validation` che invita ad archiviare (`is_archived = 1`) o eliminare prima i giroconti** | Zero perdita dati, integrità garantita, coerente con la contabilità a partita doppia | L'utente deve archiviare il conto o rimuovere i giroconti prima di eliminare | **Scelta** |

---

## 3. Decisione Architetturale Dettagliata

### 3.1 Segregazione Multi-Valuta (`ALTO-1`)

#### Backend (`db.rs` / futuro `renar-core/src/db/` e `commands.rs`)
1. Introdurre struct serializzabile:
   ```rust
   #[derive(Debug, Clone, Serialize)]
   pub struct CurrencyTotal {
       pub currency: String,
       pub total_balance_cents: i64,
       pub account_count: i64,
   }
   ```
2. Aggiornare `AccountsSummaryReport`:
   - Mantenere `pub accounts: Vec<AccountSummary>` (ogni conto esprime i saldi nella propria `account.currency`).
   - Aggiungere `pub totals_by_currency: Vec<CurrencyTotal>` ordinato deterministicamente per codice valuta ISO 4217.
   - Rimuovere la somma cieca multi-valuta dal campo `net_worth_cents` (deprecato o rimosso coordinando frontend e `browserPreview.ts`; se mantenuto temporaneamente per retrocompatibilità di tipo, deve essere `Option<i64>` valorizzato `Some(tot)` solo quando tutte le valute attive coincidono, altrimenti `None`). Scelta raccomandata: **rimuovere `net_worth_cents`** e usare `totals_by_currency` ovunque per impedire qualsiasi uso improprio futuro.
3. Aggiungere parametro `currency: Option<String>` a:
   - `get_monthly_cashflow(conn, months: Option<i64>, currency: Option<String>)`
   - `get_expenses_by_category(conn, start_date: &str, end_date: &str, currency: Option<String>)`
   - `get_budget_status(conn, month: &str, currency: Option<String>)`
   - `get_balance_history(conn, account_id: Option<i64>, start_date: &str, end_date: &str, currency: Option<String>)`
   - **Risoluzione default deterministica:** se `currency` è `None` (o vuoto), selezionare la valuta del primo conto attivo (`is_archived = 0 ORDER BY id ASC LIMIT 1`); se non esistono conti attivi, fallback esplicito `"EUR"`.
   - Normalizzare `currency` in uppercase e filtrare in SQL tramite `AND a.currency = ?` (o, per `get_balance_history` con `account_id = Some(id)`, usare la valuta del conto specificato) affinché **nessuna query sommi mai valute diverse**.

#### Frontend
- `src/types/money.ts`: aggiornare tipo `AccountsSummaryReport` (`totals_by_currency: CurrencyTotal[]`), aggiungere `CurrencyTotal`, e aggiornare le firme in `moneyApi` (`getMonthlyCashflow`, `getExpensesByCategory`, `getBudgetStatus`, `getBalanceHistory`) con parametro opzionale `currency?: string | null`.
- `src/utils/browserPreview.ts`: allineare i mock e le firme restituite (inclusa eventuale discrepanza di segno `MEDIO-9` sui dati demo).
- `src/components/LedgerView.tsx`: calcolare `totalsByCurrency` sui movimenti filtrati usando la valuta del conto di ciascun movimento. Se presente 1 sola valuta mostrare quel totale; se presenti ≥2 valute mostrare righe/badge separati per ciascuna valuta (mai una somma unica cieca).
- `src/components/DashboardView.tsx`, `src/components/ReportsView.tsx`, `src/components/BudgetsCategoriesView.tsx`, `src/components/AccountsView.tsx`: mostrare il selettore valuta quando `totals_by_currency.length > 1` e rendere ogni totale sempre etichettato con il rispettivo codice valuta.

### 3.2 Validazione Giroconti e Overflow (`ALTO-2`)
1. In `db::create_transfer(conn: &mut Connection, input: CreateTransferInput)`:
   - Caricare entrambi i conti (`from_account`, `to_account`) con `get_account`.
   - Verificare `from_account.id != to_account.id` (no auto-giroconto).
   - Verificare `from_account.currency == to_account.currency`; in caso contrario restituire `MoneyError::Validation("Giroconto tra valute diverse non supportato: ...")`.
   - Verificare `input.amount_cents.checked_neg()` per il segno opposto.
2. In `db::update_transaction(conn: &mut Connection, input: UpdateTransactionInput)`:
   - Se la transazione ha `transfer_peer_id = Some(peer_id)`:
     - Caricare il movimento collegato (`peer`) e i due conti (`new_account` per `input.account_id`, `peer_account` per `peer.account_id`).
     - Rifiutare con `MoneyError::Validation` se `input.account_id == peer.account_id` (auto-giroconto).
     - Rifiutare con `MoneyError::Validation` se `new_account.currency != peer_account.currency` (giroconto cross-valuta).
     - Calcolare l'importo speculare con `input.amount_cents.checked_neg().ok_or_else(|| MoneyError::Validation("Importo non valido (overflow)"))?` anziché `-input.amount_cents`.

### 3.3 Semantica `status` nei Giroconti (`BASSO-8`)
Lo stato di riconciliazione (`Pending` / `Cleared` / `Reconciled`) **rappresenta la verifica contro lo specifico estratto conto bancario della singola gamba**:
- Le due gambe di un giroconto appartengono a due conti diversi con tempi di valuta/estratto conto indipendenti.
- **Decisione:** `status` viene gestito **indipendentemente** per ciascuna gamba del giroconto (aggiornare `status` su una gamba non modifica silenziosamente lo `status` dell'altra). Questa semantica va commentata in codice in `update_transaction` e riflessa negli unit test.

### 3.4 Eliminazione Conto con Giroconti (`ALTO-3`)
In `db::delete_account(conn: &Connection, id: i64)` (eseguito dentro transazione atomica `conn.transaction()?` — cambiando firma a `&mut Connection` oppure usando `SAVEPOINT`/`BEGIN IMMEDIATE`):
1. Controllare l'esistenza del conto (se assente -> `MoneyError::NotFound`).
2. Eseguire query di controllo:
   ```sql
   SELECT COUNT(*) FROM transactions t1
   JOIN transactions t2 ON t1.transfer_peer_id = t2.id
   WHERE t1.account_id = ?1 AND t2.account_id != ?1
   ```
3. Se il conteggio è `> 0`, **bloccare l'eliminazione** con `MoneyError::Validation` esplicito che indica quanti giroconti collegati sono presenti e invita l'utente ad **archiviare il conto (`is_archived = 1`)** oppure a eliminare prima i giroconti collegati.
4. Solo se non esistono gambe di giroconto collegate ad altri conti procedere alla cancellazione atomica del conto.

---

## 4. Impatti su Sicurezza, Dati, Cifratura, Backup/Restore e Packaging

- **Sicurezza & Rete:** zero impatto su rete/CSP (`offline_local`). Previene panic/overflow da `i64::MIN` e stati contabili corrotti.
- **Dati & Cifratura:** nessuna modifica allo schema SQLite o alla cifratura Argon2id + AES-256-GCM per questo ADR; i vault esistenti sono pienamente compatibili (eventuali giroconti cross-valuta storici restano leggibili ma non sono più creabili/modificabili in stato invalido).
- **Backup & Restore:** pienamente retrocompatibile con `.renarbak` / `.moneybak`.
- **Packaging:** nessun impatto sul packaging; modifica di contratto IPC tra Rust (`commands.rs`) e frontend (`src/types/money.ts`) da rilasciare atomicamente nello stesso commit/versione.

---

## 5. File Coinvolti

- Backend: `src-tauri/src/db.rs` (o moduli estratti in `renar-core/src/db/` secondo ADR-006), `src-tauri/src/commands.rs`
- Frontend: `src/types/money.ts`, `src/utils/browserPreview.ts`, `src/components/LedgerView.tsx`, `src/components/DashboardView.tsx`, `src/components/ReportsView.tsx`, `src/components/BudgetsCategoriesView.tsx`, `src/components/AccountsView.tsx`

---

## 6. Criteri di Verifica Deterministici

1. **Unit test Rust (`ALTO-1`):** con un conto `EUR` (`+100.00`) e un conto `USD` (`+50.00`), `get_accounts_summary` restituisce due voci distinte in `totals_by_currency` (`EUR: 10000`, `USD: 5000`); `get_monthly_cashflow`, `get_expenses_by_category`, `get_budget_status` e `get_balance_history` filtrano strettamente per `currency` (e applicano il default deterministico).
2. **Unit test Rust (`ALTO-2`):**
   - `create_transfer` tra `EUR` e `USD` fallisce con `MoneyError::Validation`.
   - `create_transfer` sullo stesso conto fallisce con `MoneyError::Validation`.
   - `update_transaction` su giroconto che sposta la gamba sullo stesso conto del peer o su conto di valuta diversa fallisce con `MoneyError::Validation`.
   - `update_transaction` con `amount_cents = i64::MIN` su giroconto fallisce con `MoneyError::Validation` senza panic.
   - Aggiornamento `status` su una gamba non altera lo `status` dell'altra gamba (`BASSO-8`).
3. **Unit test Rust (`ALTO-3`):** `delete_account` su un conto con un giroconto verso un altro conto fallisce con `MoneyError::Validation` lasciando entrambi i conti e il giroconto intatti; dopo aver eliminato il giroconto, `delete_account` riesce.
4. **Frontend (`ALTO-1`):** `LedgerView` con movimenti filtrati in più valute mostra totali separati per valuta; `npx tsc --noEmit`, `npx vitest run`, `cargo test` e `npm run build` tutti verdi.
