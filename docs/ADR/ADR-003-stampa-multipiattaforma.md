# ADR-003: Stampa Multipiattaforma (`v0.2.2`) e Correzione Stampa Registro

- **Stato:** Approvato (regolarizzazione documentale `v0.2.2` + fix `MEDIO-8`)
- **Data:** 2026-12-29
- **Autore:** `money-architect`
- **Dipende da:** `ADR-001` (`v0.1.0 HARDENED`), `ADR-002` (`v0.2.0` / `v0.2.1`)
- **Finding Audit collegati:** `BASSO-5` (regolarizzazione documentale `ADR-003` mancante), `MEDIO-8` (dati stantii su 0 movimenti e troncamento `limit: 5000`)

---

## 1. Contesto e Problema

In `v0.2.2` è stata introdotta la stampa multipiattaforma (macOS WKWebView, Windows WebView2 e Browser Vite) tramite `core:webview:allow-print` e l'helper `printCurrentView` in `src/utils/print.ts`, ma mancava il relativo documento formale in `docs/ADR/` (`BASSO-5`).

Inoltre, il Super Audit ha rilevato due difetti residui nel flusso di stampa del registro movimenti in `src/components/LedgerView.tsx` (`MEDIO-8`):
1. **Dati stantii con 0 movimenti:** il `useMemo` `printRowsWithBalance` usa `printTransactions.length > 0 ? printTransactions : transactions`. Se l'utente stampa un conto con 0 movimenti, `printTransactions` è `[]` e la vista stampa erroneamente il fallback `transactions` (i movimenti correnti di altri conti/filtri).
2. **Troncamento silenzioso a `limit: 5000`:** `handleExecutePrint` richiama `moneyApi.listTransactions({ account_id: printAccountId ?? null, limit: 5000 })`. Oltre 5.000 movimenti il registro stampato viene troncato senza avviso, falsando anche la colonna "Rimanenza".

---

## 2. Opzioni Valutate e Alternative Scartate

| Opzione | Pro | Contro | Esito |
| :--- | :--- | :--- | :--- |
| **A. `window.print()` diretto senza capability Tauri** | Nessuna modifica a `default.json` | Su macOS WKWebView (`tauri` v2) `window.print()` invoca `plugin:webview\|print` che fallisce per permesso negato; errori Promise non catturati | Scartata |
| **B. Generazione PDF server/CLI esterna** | Controllo tipografico totale | Dipendenza binaria pesante per packaging desktop offline, complessità multipiattaforma | Scartata |
| **C. Capability least-privilege `core:webview:allow-print` + helper `printCurrentView` + stato `printLoaded`** | Zero dipendenze aggiuntive, funziona su WKWebView, WebView2 e browser Vite, gestione errori Promise deterministica | Dipende dal motore di stampa OS / `@media print` CSS | **Scelta** |

### Gestione limite movimenti in stampa (`MEDIO-8`)
- **Opzione scartata:** alzare semplicemente `limit: 5000` a `limit: 50000` — sposta soltanto la soglia del troncamento silenzioso.
- **Opzione scelta:** caricare l'intero set di movimenti del conto selezionato (nessun `limit` in `listTransactions`, o paginazione esauriente lato caller finché il backend restituisce un blocco vuoto) prima di stampare, tracciando il completamento tramite booleano `printLoaded` invece di `printTransactions.length > 0`.

---

## 3. Decisione Architetturale Dettagliata

### 3.1 Capability Least-Privilege (Tauri v2)
In `src-tauri/capabilities/default.json`, sul solo window label `["main"]`, è abilitato il permesso:
```json
"permissions": ["core:default", "core:webview:allow-print", "updater:default"]
```
Nessun altro permesso webview o filesystem generico viene aperto.

### 3.2 Helper Multipiattaforma `printCurrentView` (`src/utils/print.ts`)
- Firma reale: `export function printCurrentView(onError?: (msg: string) => void): void`
- Invoca `window.print()` e verifica con `isThenable(result)` se restituisce una Promise (caso macOS WKWebView via `plugin:webview|print`).
- In caso di eccezione sincrona o rejection asincrona, formatta il dettaglio tramite `extractErrorMessage(err)` e notifica `onError("Impossibile avviare la stampa: ...")`.
- Riutilizzato da `src/components/LedgerView.tsx` e `src/components/ReportsView.tsx`.

### 3.3 Correzione `MEDIO-8` in `src/components/LedgerView.tsx`
1. Introdurre stato booleano `const [printLoaded, setPrintLoaded] = useState(false);`.
2. In `handleExecutePrint`:
   - Caricare tutti i movimenti per `printAccountId ?? null` senza troncamento silenzioso a `5000` (es. omettendo `limit`, previo controllo della firma `TransactionFilter` in `src-tauri/src/db.rs` e `src/types/money.ts`).
   - Valorizzare `setPrintTransactions(rows)` e `setPrintLoaded(true)`.
   - Mantenere `setPrintModalOpen(false)` e richiamare `printCurrentView(onError)` al tick successivo.
3. In `printRowsWithBalance`:
   - Sostituire `printTransactions.length > 0 ? printTransactions : transactions` con `printLoaded ? printTransactions : transactions`.
   - In questo modo, se un conto ha 0 movimenti, viene stampata correttamente un'intestazione valida con tabella vuota (nessun dato stantio da altri conti).
4. Reimpostare `setPrintLoaded(false)` quando si cambia conto/chiusura ciclo di stampa se necessario per evitare stati residui tra stampe successive.

---

## 4. Impatti su Sicurezza, Dati, Cifratura, Backup/Restore e Packaging

- **Sicurezza & Rete:** invariato il perimetro `offline_local` (`connect-src 'none'`, zero telemetria). `core:webview:allow-print` è limitato a `windows: ["main"]`.
- **Dati & Cifratura:** sola lettura; nessuna modifica allo schema SQLite né ai meccanismi Argon2id + AES-256-GCM.
- **Backup & Restore:** nessun impatto su `.renarbak` / `.moneybak`.
- **Packaging:** compatibile con macOS (Universal `.app`/`.dmg`), Windows (`.exe`/`.msi`) e preview browser Vite senza dipendenze aggiuntive.

---

## 5. File Coinvolti

- `src-tauri/capabilities/default.json` (permesso `core:webview:allow-print` su `["main"]`)
- `src/utils/print.ts` (helper `printCurrentView`)
- `src/__tests__/print.test.ts` (unit test helper stampa)
- `src/components/LedgerView.tsx` (fix `MEDIO-8`: `printLoaded` + rimozione troncamento silenzioso `limit: 5000`)
- `src/components/ReportsView.tsx` (uso `printCurrentView`)
- `src/index.css` (`@media print`)

---

## 6. Criteri di Verifica Deterministici

1. `src-tauri/capabilities/default.json` contiene `"core:webview:allow-print"` limitato a `"windows": ["main"]`.
2. `npx vitest run` verifica `src/__tests__/print.test.ts` (caso sincrono `void`, Promise risolta, Promise rifiutata, eccezione sincrona).
3. Test manuale/automatico in `LedgerView`:
   - Selezionando per la stampa un conto con **0 movimenti** (mentre un altro conto ha movimenti caricati in pagina), la vista stampata mostra 0 righe e non i movimenti dell'altro conto.
   - Con più di 5.000 movimenti sul conto selezionato, la stampa non tronca silenziosamente il registro né altera la colonna "Rimanenza".
4. `npx tsc --noEmit`, `npx vitest run` e `npm run build` terminano con esito `PASS`.
