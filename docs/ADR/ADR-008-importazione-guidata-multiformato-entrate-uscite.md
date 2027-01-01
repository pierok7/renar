# ADR-008: Importazione Guidata Multi-Formato (`CSV`, `XLS`, `XLSX`, `PDF`) con Colonne Entrate/Uscite e Filtro Periodo

- **Stato:** Approvato / Implementato
- **Data:** 2027-01-01
- **Autore:** `money-architect`
- **Dipende da:** `ADR-001`, `ADR-004`, `ADR-005`, `ADR-006`
- **Versione target:** `v0.3.0`

---

## 1. Contesto e Problema

Il flusso di importazione precedente (`ADR-001`/`ADR-005`) supportava esclusivamente file `*.csv` con una singola colonna `Importo` (con segno positivo/negativo). Nella pratica bancaria europea e negli estratti conto reali emergono quattro limiti concreti:
1. Molte banche rilasciano esportazioni native in **Excel** (`*.xls`, `*.xlsx`) o estratti conto **PDF testuali**, costringendo l'utente a conversioni manuali esterne o a strumenti online incompatibili con la filosofia 100% offline.
2. Numerosi tracciati bancari separano i movimenti in due colonne distinte (**Entrate/Avere/Dare** e **Uscite**), rendendo scomoda o impossibile l'importazione con un unico campo `Importo`.
3. Gli estratti conto PDF contengono intestazioni, piè di pagina, saldi iniziali/finali e riquadri riepilogativi che non devono essere importati come movimenti.
4. I file esportati possono includere **date seriali Excel**, anni a 2 cifre (`DD/MM/YY`, `MM/DD/YY`, `DD.MM.YY`, ecc.) e righe completamente vuote che non dovrebbero bloccare l'importazione.

---

## 2. Opzioni Valutate e Alternative Scartate

| Aspetto | Opzione scartata | Opzione scelta | Motivazione |
| :--- | :--- | :--- | :--- |
| **Parsing Excel (`.xls`/`.xlsx`)** | Binding FFI / subprocess Python o servizi esterni | Crate pure-Rust **`calamine`** in `renar-core` | 100% offline, cross-platform Windows/macOS/Linux, nessuna dipendenza runtime esterna |
| **Parsing PDF testuali** | Librerie C (`pdfium`/`poppler`) o OCR remoto | Crate pure-Rust **`lopdf`** in `renar-core` | Nessun binario esterno, compilazione deterministica, supporto estrazione testo movimenti con limiti di pagina |
| **Mappatura importi** | Mantenere solo `Colonna Importo` firmata | Sostituire `Colonna Importo` con **`Colonna Entrate`** (`+abs`) e **`Colonna Uscite`** (`-abs`) | Copre nativamente sia tracciati a doppia colonna sia file a colonna singola mappata in modo esplicito |
| **Controllo periodo** | Importare sempre l'intero file senza filtro | Filtro periodo opzionale (`Mensile / Trimestrale / Semestrale / Annuale / Personalizzato`) | Consente importazioni incrementali pulite e riduce il rischio di duplicati |

---

## 3. Decisione Architetturale Dettagliata

### 3.1 Formati Supportati e Pipeline Unificata
L'importazione guidata 100% offline supporta:
- `*.csv` (delimitatore rilevato/selezionabile, encoding UTF-8 / fallback sicuro)
- `*.xls` (Excel 97-2003 tramite `calamine`)
- `*.xlsx` (OpenXML tramite `calamine`)
- `*.pdf` (estratti conto PDF testuali tramite `lopdf`, con estrazione dei soli movimenti tabellari/cronologici ed esclusione automatica di intestazioni, totali e saldi riepilogativi)

Tutti i formati convergono in una rappresentazione tabellare normalizzata in memoria prima della preview e del commit transazionale nel vault SQLite.

### 3.2 Modello Colonne `Entrate` / `Uscite`
- Il campo legacy `Colonna Importo` viene sostituito dalla coppia esplicita:
  - **`Colonna Entrate`:** ogni valore numerico valido viene normalizzato a **`+abs(valore)`** (importo positivo in centesimi `i64`).
  - **`Colonna Uscite`:** ogni valore numerico valido viene normalizzato a **`-abs(valore)`** (importo negativo in centesimi `i64`).
- Se su una stessa riga una sola delle due colonne è valorizzata, viene applicato il relativo segno normalizzato.
- Le righe completamente vuote vengono saltate silenziosamente (**silent skip**) senza generare falsi errori di validazione.

### 3.3 Parsing Date Flessibile
Il parser date supporta:
- formati ISO e europei/anglosassoni completi (`YYYY-MM-DD`, `DD/MM/YYYY`, `DD-MM-YYYY`, `DD.MM.YYYY`, `MM/DD/YYYY`);
- anni a **2 cifre** (`DD/MM/YY`, `MM/DD/YY`, `DD.MM.YY`, `DD-MM-YY`), normalizzati in modo deterministico a 4 cifre (`YYYY-MM-DD`);
- **date seriali Excel** (numero di giorni rispetto all'epoca Excel, con gestione corretta del leap-year bug 1900 di Excel).

### 3.4 Filtro Periodo nella Preview Guidata
Durante l'importazione guidata l'utente può filtrare i movimenti da importare secondo uno dei seguenti preset:
- **Mensile**
- **Trimestrale**
- **Semestrale**
- **Annuale**
- **Personalizzato** (intervallo esplicito data inizio / data fine)

Il filtro viene applicato dopo il parsing delle date e prima dell'inserimento transazionale, consentendo di visualizzare in anteprima il conteggio esatto delle righe incluse e di quelle escluse.

### 3.5 Limiti di Sicurezza e Guardrail Hardening
Ogni operazione di lettura/anteprima/importazione applica rigorosamente i seguenti vincoli in `renar-core`:
- **`ensure_unlocked()`:** vault obbligatoriamente sbloccato prima di qualsiasi operazione di parsing o preview.
- **`ensure_regular_file()`:** rifiuto di symlink, directory o file speciali (protezione TOCTOU).
- **`MAX_IMPORT_BYTES = 64 MiB`:** limite massimo dimensione file in ingresso.
- **`MAX_IMPORT_ROWS = 100_000`:** limite massimo righe tabellari elaborate.
- **`MAX_IMPORT_COLS = 128`:** limite massimo colonne per riga.
- **`MAX_PDF_PAGES = 500`:** limite massimo pagine elaborate per estratti conto PDF.
- **Sanitizzazione e validazione:** aritmetica `i64` in centesimi con controlli anti-overflow e protezione formula injection lato export (`sanitize_csv_cell`).

---

## 4. Impatti su Sicurezza, Dati, Cifratura e UX

- **Sicurezza & Privacy:** zero chiamate di rete; tutto il parsing di CSV, XLS, XLSX e PDF avviene localmente in memoria tramite crate pure-Rust.
- **Integrità Dati:** il commit dell'importazione resta transazionale; in caso di errore di scrittura del vault lo stato resta coerente (ADR-005).
- **UX:** wizard unificato che guida l'utente da selezione file → mappatura `Colonna Entrate` / `Colonna Uscite` → filtro periodo → anteprima movimenti validati → conferma importazione.

---

## 5. File Coinvolti

- `src-tauri/renar-core/Cargo.toml` (dipendenze pure-Rust `calamine`, `lopdf`)
- `src-tauri/renar-core/src/io_ops/*` (parser CSV/XLS/XLSX/PDF, limiti di sicurezza, parsing date seriali e 2-digit year, normalizzazione Entrate/Uscite)
- `src-tauri/src/commands.rs` (comandi Tauri preview/import multi-formato)
- Frontend wizard di importazione in `src/components/tools/*` e tipi condivisi in `src/types/money.ts`

---

## 6. Criteri di Verifica Deterministici

1. Importazione verificata con unit test in `renar-core` per `CSV`, `XLS`/`XLSX` e `PDF` testuale.
2. Verifica esplicita della normalizzazione `Colonna Entrate` → `+abs` e `Colonna Uscite` → `-abs`.
3. Verifica parsing date seriali Excel e formati con anno a 2 cifre (`DD/MM/YY`, `MM/DD/YY`, `DD.MM.YY`).
4. Verifica skip silenzioso delle righe vuote e applicazione corretta del filtro periodo (`Mensile / Trimestrale / Semestrale / Annuale / Personalizzato`).
5. Verifica del rifiuto controllato di symlink, vault bloccato e file che superano `MAX_IMPORT_BYTES`, `MAX_IMPORT_ROWS`, `MAX_IMPORT_COLS` o `MAX_PDF_PAGES`.
