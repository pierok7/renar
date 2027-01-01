import { FormEvent, useMemo } from "react";
import { AlertTriangle, FolderOpen, Upload } from "lucide-react";
import { Account, ImportPreview, ImportResult } from "../../types/money";
import { formatDateIt } from "../../utils/format";
import {
  countRowsByPeriod,
  CSV_DELIMITER_OPTIONS,
  formatDelimiterLabel,
  formatImportFormatLabel,
  formatPeriodKindLabel,
  IMPORT_PERIOD_OPTIONS,
  ImportPeriodKind,
} from "../../utils/importHelpers";
import { ImportPreviewTable } from "./ImportPreviewTable";

interface ImportWizardCardProps {
  accounts: Account[];
  importPath: string;
  importPreview: ImportPreview | null;
  loadingPreview: boolean;
  csvDelimiter: string | null;
  importAccountId: number;
  hasHeader: boolean;
  dateCol: number;
  payeeCol: number;
  incomeCol: number;
  expenseCol: number;
  notesCol: number;
  categoryCol: number;
  periodKind: ImportPeriodKind;
  dateFrom: string;
  dateTo: string;
  excludedRows: Set<number>;
  importing: boolean;
  importResult: ImportResult | null;
  onPickFile: () => void;
  onSheetChange: (sheetName: string) => void;
  onDelimiterChange: (delimiter: string | null) => void;
  onAccountChange: (accountId: number) => void;
  onHasHeaderChange: (hasHeader: boolean) => void;
  onDateColChange: (col: number) => void;
  onPayeeColChange: (col: number) => void;
  onIncomeColChange: (col: number) => void;
  onExpenseColChange: (col: number) => void;
  onNotesColChange: (col: number) => void;
  onCategoryColChange: (col: number) => void;
  onPeriodKindChange: (kind: ImportPeriodKind) => void;
  onDateFromChange: (val: string) => void;
  onDateToChange: (val: string) => void;
  onToggleRow: (originalIndex: number) => void;
  onToggleAllRows: (totalSampleRows: number) => void;
  onSubmit: (e: FormEvent) => void;
}

const MAX_DISPLAYED_ERRORS = 5;

export function ImportWizardCard({
  accounts,
  importPath,
  importPreview,
  loadingPreview,
  csvDelimiter,
  importAccountId,
  hasHeader,
  dateCol,
  payeeCol,
  incomeCol,
  expenseCol,
  notesCol,
  categoryCol,
  periodKind,
  dateFrom,
  dateTo,
  excludedRows,
  importing,
  importResult,
  onPickFile,
  onSheetChange,
  onDelimiterChange,
  onAccountChange,
  onHasHeaderChange,
  onDateColChange,
  onPayeeColChange,
  onIncomeColChange,
  onExpenseColChange,
  onNotesColChange,
  onCategoryColChange,
  onPeriodKindChange,
  onDateFromChange,
  onDateToChange,
  onToggleRow,
  onToggleAllRows,
  onSubmit,
}: ImportWizardCardProps) {
  const isPdf = importPreview?.format.toLowerCase() === "pdf";
  const isCsv = importPreview?.format.toLowerCase() === "csv";
  const hasMultipleSheets = (importPreview?.sheets.length ?? 0) > 1;
  const sampleRows = importPreview?.sample_rows ?? [];
  const hasDetectedPeriod = Boolean(
    importPreview?.detected_period_start ||
      importPreview?.detected_period_end ||
      importPreview?.detected_period_kind
  );

  const estimatedTotalRows = importPreview
    ? !isPdf && !hasHeader
      ? importPreview.total_rows + 1
      : importPreview.total_rows
    : 0;

  const columnOptions = useMemo(() => {
    if (!importPreview) return [];
    return importPreview.headers.map((h, i) => ({
      idx: i,
      label:
        !isPdf && !hasHeader
          ? `Colonna ${i + 1}`
          : h
            ? `${i + 1}: ${h}`
            : `Colonna ${i + 1}`,
    }));
  }, [importPreview, isPdf, hasHeader]);

  const rowsForPeriodCount = useMemo(() => {
    if (!importPreview) return [];
    return !isPdf && !hasHeader
      ? [importPreview.headers, ...importPreview.sample_rows]
      : importPreview.sample_rows;
  }, [importPreview, isPdf, hasHeader]);

  const periodCounts = useMemo(
    () =>
      countRowsByPeriod(
        rowsForPeriodCount,
        dateCol,
        dateFrom,
        dateTo,
        isPdf ? excludedRows : undefined
      ),
    [rowsForPeriodCount, dateCol, dateFrom, dateTo, isPdf, excludedRows]
  );

  const hasPeriodFilter = Boolean(dateFrom.trim() || dateTo.trim());
  const isPartialPreview =
    !isPdf && estimatedTotalRows > rowsForPeriodCount.length;

  const resultAlertClass = !importResult
    ? ""
    : importResult.imported_count === 0 && importResult.errors.length > 0
      ? "alert alert-error"
      : importResult.errors.length > 0
        ? "alert alert-warning"
        : "alert alert-success";

  const remainingErrors = importResult
    ? Math.max(0, importResult.errors.length - MAX_DISPLAYED_ERRORS)
    : 0;

  return (
    <div className="card">
      <div className="card-header">
        <span className="card-title">
          <Upload size={16} />
          Importazione Guidata (CSV, XLS, XLSX, PDF)
        </span>
        <button
          type="button"
          className="btn btn-primary"
          disabled={loadingPreview}
          onClick={onPickFile}
        >
          <FolderOpen size={14} />
          {loadingPreview ? "Lettura file..." : "Seleziona File"}
        </button>
      </div>
      <div className="card-body stack-sm">
        {!importPreview ? (
          <div className="text-secondary" style={{ fontSize: 13 }}>
            Seleziona un file <code>.csv</code>, <code>.xls</code>,{" "}
            <code>.xlsx</code> o <code>.pdf</code> esportato dalla tua banca per
            mappare le colonne, scegliere il periodo di riferimento e importare i
            movimenti evitando duplicati.
          </div>
        ) : (
          <form onSubmit={onSubmit} className="stack-sm">
            <div className="alert alert-info">
              <span>
                File: <strong>{importPath}</strong> — Formato:{" "}
                <strong>{formatImportFormatLabel(importPreview.format)}</strong>{" "}
                — <strong>{estimatedTotalRows}</strong>{" "}
                {!isPdf && !hasHeader
                  ? "righe dati (inclusa la prima riga senza intestazione)"
                  : "righe rilevate"}
                {importPreview.delimiter ? (
                  <>
                    {" "}
                    (delimitatore:{" "}
                    <code>{formatDelimiterLabel(importPreview.delimiter)}</code>)
                  </>
                ) : null}
              </span>
            </div>

            {importPreview.warnings.length > 0 && (
              <div
                className="alert alert-warning"
                style={{
                  flexDirection: "column",
                  alignItems: "flex-start",
                  gap: 4,
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <AlertTriangle size={15} style={{ flexShrink: 0 }} />
                  <strong>Avvisi rilevati durante la lettura del file:</strong>
                </div>
                <ul style={{ margin: "2px 0 0 18px", fontSize: 12 }}>
                  {importPreview.warnings.map((w, idx) => (
                    <li key={idx}>{w}</li>
                  ))}
                </ul>
              </div>
            )}

            <div
              className={
                hasMultipleSheets || isCsv ? "form-grid-3" : "form-grid-2"
              }
            >
              <div className="field">
                <label htmlFor="import-acc">Conto di destinazione</label>
                <select
                  id="import-acc"
                  className="select"
                  value={importAccountId}
                  onChange={(e) => onAccountChange(Number(e.target.value))}
                >
                  {accounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.name}
                    </option>
                  ))}
                </select>
              </div>

              {isCsv && (
                <div className="field">
                  <label htmlFor="import-csv-delim">Delimitatore CSV</label>
                  <select
                    id="import-csv-delim"
                    className="select"
                    value={csvDelimiter ?? ""}
                    disabled={loadingPreview}
                    onChange={(e) => onDelimiterChange(e.target.value || null)}
                  >
                    {CSV_DELIMITER_OPTIONS.map((opt) => (
                      <option key={opt.value || "auto"} value={opt.value}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </div>
              )}

              {hasMultipleSheets && (
                <div className="field">
                  <label htmlFor="import-sheet">Foglio di lavoro</label>
                  <select
                    id="import-sheet"
                    className="select"
                    value={
                      importPreview.selected_sheet ?? importPreview.sheets[0]
                    }
                    disabled={loadingPreview}
                    onChange={(e) => onSheetChange(e.target.value)}
                  >
                    {importPreview.sheets.map((sheet) => (
                      <option key={sheet} value={sheet}>
                        {sheet}
                      </option>
                    ))}
                  </select>
                </div>
              )}

              <div className="field">
                <label htmlFor="import-date-col">Colonna Data *</label>
                <select
                  id="import-date-col"
                  className="select"
                  value={dateCol}
                  onChange={(e) => onDateColChange(Number(e.target.value))}
                >
                  {columnOptions.map((c) => (
                    <option key={c.idx} value={c.idx}>
                      {c.label}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <div className="form-grid-3">
              <div className="field">
                <label htmlFor="import-payee-col">Colonna Beneficiario *</label>
                <select
                  id="import-payee-col"
                  className="select"
                  value={payeeCol}
                  onChange={(e) => onPayeeColChange(Number(e.target.value))}
                >
                  {columnOptions.map((c) => (
                    <option key={c.idx} value={c.idx}>
                      {c.label}
                    </option>
                  ))}
                </select>
              </div>

              <div className="field">
                <label htmlFor="import-income-col">Colonna Entrate</label>
                <select
                  id="import-income-col"
                  className="select"
                  value={incomeCol}
                  onChange={(e) => onIncomeColChange(Number(e.target.value))}
                >
                  <option value={-1}>— Nessuna —</option>
                  {columnOptions.map((c) => (
                    <option key={c.idx} value={c.idx}>
                      {c.label}
                    </option>
                  ))}
                </select>
              </div>

              <div className="field">
                <label htmlFor="import-expense-col">Colonna Uscite</label>
                <select
                  id="import-expense-col"
                  className="select"
                  value={expenseCol}
                  onChange={(e) => onExpenseColChange(Number(e.target.value))}
                >
                  <option value={-1}>— Nessuna —</option>
                  {columnOptions.map((c) => (
                    <option key={c.idx} value={c.idx}>
                      {c.label}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <div className="form-grid-2">
              <div className="field">
                <label htmlFor="import-notes-col">Colonna Note (opz.)</label>
                <select
                  id="import-notes-col"
                  className="select"
                  value={notesCol}
                  onChange={(e) => onNotesColChange(Number(e.target.value))}
                >
                  <option value={-1}>— Nessuna —</option>
                  {columnOptions.map((c) => (
                    <option key={c.idx} value={c.idx}>
                      {c.label}
                    </option>
                  ))}
                </select>
              </div>

              <div className="field">
                <label htmlFor="import-cat-col">
                  Colonna Categoria (opz.)
                </label>
                <select
                  id="import-cat-col"
                  className="select"
                  value={categoryCol}
                  onChange={(e) => onCategoryColChange(Number(e.target.value))}
                >
                  <option value={-1}>— Nessuna —</option>
                  {columnOptions.map((c) => (
                    <option key={c.idx} value={c.idx}>
                      {c.label}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            {/* Periodo di riferimento (evidenziato per PDF, disponibile per tutti i formati) */}
            <div
              style={{
                padding: "12px 14px",
                borderRadius: "var(--radius-sm)",
                border: isPdf
                  ? "1px solid var(--accent)"
                  : "1px solid var(--border)",
                background: isPdf ? "var(--bg-subtle)" : "transparent",
              }}
              className="stack-sm"
            >
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  flexWrap: "wrap",
                  gap: 8,
                }}
              >
                <strong style={{ fontSize: 13 }}>
                  Periodo di riferimento
                  {isPdf ? " (verifica consigliata per PDF)" : " (opzionale)"}
                </strong>
                {hasDetectedPeriod && (
                  <span className="text-secondary" style={{ fontSize: 12 }}>
                    Rilevato:{" "}
                    <strong>
                      {formatPeriodKindLabel(importPreview.detected_period_kind)}
                    </strong>
                    {importPreview.detected_period_start
                      ? ` • dal ${formatDateIt(importPreview.detected_period_start)}`
                      : ""}
                    {importPreview.detected_period_end
                      ? ` al ${formatDateIt(importPreview.detected_period_end)}`
                      : ""}
                  </span>
                )}
              </div>

              <div className="form-grid-3">
                <div className="field">
                  <label htmlFor="import-period-kind">Intervallo</label>
                  <select
                    id="import-period-kind"
                    className="select"
                    value={periodKind}
                    onChange={(e) =>
                      onPeriodKindChange(e.target.value as ImportPeriodKind)
                    }
                  >
                    {IMPORT_PERIOD_OPTIONS.map((opt) => (
                      <option key={opt.value} value={opt.value}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="field">
                  <label htmlFor="import-date-from">Data da</label>
                  <input
                    id="import-date-from"
                    type="date"
                    className="input"
                    value={dateFrom}
                    onChange={(e) => onDateFromChange(e.target.value)}
                  />
                </div>

                <div className="field">
                  <label htmlFor="import-date-to">Data a</label>
                  <input
                    id="import-date-to"
                    type="date"
                    className="input"
                    value={dateTo}
                    onChange={(e) => onDateToChange(e.target.value)}
                  />
                </div>
              </div>

              {rowsForPeriodCount.length > 0 &&
                (hasPeriodFilter || periodCounts.excludedManually > 0) && (
                  <div className="text-secondary" style={{ fontSize: 12 }}>
                    Stima periodo: <strong>{periodCounts.included}</strong>{" "}
                    incluse, <strong>{periodCounts.outOfPeriod}</strong> fuori
                    periodo
                    {periodCounts.excludedManually > 0
                      ? `, ${periodCounts.excludedManually} escluse manualmente`
                      : ""}
                    {periodCounts.unparseableDate > 0
                      ? `, ${periodCounts.unparseableDate} con data non leggibile`
                      : ""}
                    {isPartialPreview
                      ? ` (anteprima parziale: ${rowsForPeriodCount.length} su ${estimatedTotalRows} righe)`
                      : ` (su ${periodCounts.total} righe)`}
                    .
                  </div>
                )}
            </div>

            {!isPdf && (
              <label
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 8,
                  fontSize: 13,
                  cursor: "pointer",
                }}
              >
                <input
                  type="checkbox"
                  checked={hasHeader}
                  onChange={(e) => onHasHeaderChange(e.target.checked)}
                />
                La prima riga contiene le intestazioni di colonna
              </label>
            )}

            <ImportPreviewTable
              headers={importPreview.headers}
              sampleRows={sampleRows}
              isPdf={isPdf}
              hasHeader={hasHeader}
              totalRows={importPreview.total_rows}
              excludedRows={excludedRows}
              onToggleRow={onToggleRow}
              onToggleAllRows={onToggleAllRows}
            />

            <div style={{ display: "flex", justifyContent: "flex-end" }}>
              <button
                type="submit"
                className="btn btn-primary"
                disabled={importing || loadingPreview}
              >
                <Upload size={14} />
                {importing ? "Importazione in corso..." : "Esegui Importazione"}
              </button>
            </div>
          </form>
        )}

        {importResult && (
          <div
            className={resultAlertClass}
            style={{
              flexDirection: "column",
              alignItems: "flex-start",
              gap: 4,
            }}
          >
            <div>
              <strong>
                {importResult.imported_count === 0 &&
                importResult.errors.length > 0
                  ? "Importazione non riuscita:"
                  : "Importazione completata:"}
              </strong>{" "}
              {importResult.imported_count} movimenti importati,{" "}
              {importResult.skipped_duplicates} duplicati saltati,{" "}
              {importResult.skipped_out_of_period} fuori periodo,{" "}
              {importResult.skipped_empty} righe vuote saltate.
            </div>
            {importResult.errors.length > 0 && (
              <div style={{ fontSize: 12, color: "var(--expense)" }}>
                Errori ({importResult.errors.length}):{" "}
                {importResult.errors.slice(0, MAX_DISPLAYED_ERRORS).join(" | ")}
                {remainingErrors > 0 ? ` ...e altri ${remainingErrors} errori` : ""}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
