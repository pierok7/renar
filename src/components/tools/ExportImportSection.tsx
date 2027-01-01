import { FormEvent, useEffect, useRef, useState } from "react";
import {
  Account,
  ExportColumnKey,
  ExportResult,
  ImportColumnMapping,
  ImportPreview,
  ImportResult,
  moneyApi,
} from "../../types/money";
import { extractErrorMessage, todayIso } from "../../utils/format";
import {
  classifyPeriodKind,
  computePeriodRange,
  detectImportColumns,
  ImportPeriodKind,
  normalizePeriodKind,
  validateImportMapping,
} from "../../utils/importHelpers";
import { ExportDataCard } from "./ExportDataCard";
import { ImportWizardCard } from "./ImportWizardCard";

interface ExportImportSectionProps {
  accounts: Account[];
  onDataChanged: (msg?: string) => void;
  onError: (msg: string) => void;
}

const ALL_EXPORT_COLS: ExportColumnKey[] = [
  "date",
  "account",
  "payee",
  "category",
  "status",
  "amount",
  "balance",
];

const ESSENTIAL_EXPORT_COLS: ExportColumnKey[] = [
  "date",
  "payee",
  "amount",
  "balance",
];

export function ExportImportSection({
  accounts,
  onDataChanged,
  onError,
}: ExportImportSectionProps) {
  const requestIdRef = useRef(0);

  // Guided Import state (CSV, XLS, XLSX, PDF)
  const [importPath, setImportPath] = useState("");
  const [importPreview, setImportPreview] = useState<ImportPreview | null>(
    null
  );
  const [loadingPreview, setLoadingPreview] = useState(false);
  const [csvDelimiter, setCsvDelimiter] = useState<string | null>(null);
  const [importAccountId, setImportAccountId] = useState<number>(() => {
    const active = accounts.find((a) => !a.is_archived);
    return active?.id ?? accounts[0]?.id ?? 0;
  });
  const [hasHeader, setHasHeader] = useState(true);
  const [dateCol, setDateCol] = useState(0);
  const [payeeCol, setPayeeCol] = useState(1);
  const [incomeCol, setIncomeCol] = useState<number>(-1);
  const [expenseCol, setExpenseCol] = useState<number>(-1);
  const [notesCol, setNotesCol] = useState<number>(-1);
  const [categoryCol, setCategoryCol] = useState<number>(-1);
  const [periodKind, setPeriodKind] = useState<ImportPeriodKind>("all");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [excludedRows, setExcludedRows] = useState<Set<number>>(new Set());
  const [importing, setImporting] = useState(false);
  const [importResult, setImportResult] = useState<ImportResult | null>(null);

  // Export state
  const [exportAccountId, setExportAccountId] = useState<number | null>(null);
  const [exportColumns, setExportColumns] =
    useState<ExportColumnKey[]>(ALL_EXPORT_COLS);
  const [exporting, setExporting] = useState(false);
  const [lastExport, setLastExport] = useState<ExportResult | null>(null);

  // Keep importAccountId synchronized when accounts list changes
  useEffect(() => {
    if (accounts.length === 0) {
      setImportAccountId(0);
      return;
    }
    if (!accounts.some((a) => a.id === importAccountId)) {
      const firstActive = accounts.find((a) => !a.is_archived);
      setImportAccountId(firstActive?.id ?? accounts[0].id);
    }
  }, [accounts, importAccountId]);

  const applyPreview = (prev: ImportPreview) => {
    setImportPreview(prev);
    const detected = detectImportColumns(prev.headers);
    setDateCol(detected.date_col);
    setPayeeCol(detected.payee_col);
    setIncomeCol(detected.income_col ?? -1);
    setExpenseCol(detected.expense_col ?? -1);
    setNotesCol(detected.notes_col ?? -1);
    setCategoryCol(detected.category_col ?? -1);

    const isPdfFormat = prev.format.toLowerCase() === "pdf";
    setHasHeader(!isPdfFormat);
    setExcludedRows(new Set());

    const start = prev.detected_period_start ?? "";
    const end = prev.detected_period_end ?? "";
    setDateFrom(start);
    setDateTo(end);
    const detectedKind =
      normalizePeriodKind(prev.detected_period_kind) ??
      classifyPeriodKind(start || null, end || null);
    setPeriodKind(detectedKind);
  };

  const handlePickImportFile = async () => {
    setImportResult(null);
    let picked: string | null = null;
    try {
      picked = await moneyApi.pickImportFile();
    } catch (err) {
      onError(extractErrorMessage(err));
      return;
    }
    if (!picked) return;

    const reqId = ++requestIdRef.current;
    setLoadingPreview(true);
    try {
      const prev = await moneyApi.previewImport(picked, null, null);
      if (reqId !== requestIdRef.current) return;
      setImportPath(picked);
      setCsvDelimiter(null);
      applyPreview(prev);
    } catch (err) {
      if (reqId !== requestIdRef.current) return;
      onError(extractErrorMessage(err));
    } finally {
      if (reqId === requestIdRef.current) {
        setLoadingPreview(false);
      }
    }
  };

  const handleSheetChange = async (sheetName: string) => {
    if (!importPath) return;
    const reqId = ++requestIdRef.current;
    setLoadingPreview(true);
    setImportResult(null);
    try {
      const prev = await moneyApi.previewImport(
        importPath,
        sheetName,
        csvDelimiter
      );
      if (reqId !== requestIdRef.current) return;
      applyPreview(prev);
    } catch (err) {
      if (reqId !== requestIdRef.current) return;
      onError(extractErrorMessage(err));
    } finally {
      if (reqId === requestIdRef.current) {
        setLoadingPreview(false);
      }
    }
  };

  const handleDelimiterChange = async (nextDelimiter: string | null) => {
    if (!importPath) return;
    const reqId = ++requestIdRef.current;
    setLoadingPreview(true);
    setImportResult(null);
    try {
      const prev = await moneyApi.previewImport(
        importPath,
        importPreview?.selected_sheet ?? null,
        nextDelimiter
      );
      if (reqId !== requestIdRef.current) return;
      setCsvDelimiter(nextDelimiter);
      applyPreview(prev);
    } catch (err) {
      if (reqId !== requestIdRef.current) return;
      onError(extractErrorMessage(err));
    } finally {
      if (reqId === requestIdRef.current) {
        setLoadingPreview(false);
      }
    }
  };

  const handlePeriodKindChange = (nextKind: ImportPeriodKind) => {
    setPeriodKind(nextKind);
    if (nextKind === "custom") return;
    const reference = dateFrom || dateTo || todayIso();
    const range = computePeriodRange(nextKind, reference);
    setDateFrom(range.date_from ?? "");
    setDateTo(range.date_to ?? "");
  };

  const handleDateFromChange = (val: string) => {
    setDateFrom(val);
    setPeriodKind(classifyPeriodKind(val || null, dateTo || null));
  };

  const handleDateToChange = (val: string) => {
    setDateTo(val);
    setPeriodKind(classifyPeriodKind(dateFrom || null, val || null));
  };

  const toggleExcludedRow = (rowIndex: number) => {
    setExcludedRows((prev) => {
      const next = new Set(prev);
      if (next.has(rowIndex)) {
        next.delete(rowIndex);
      } else {
        next.add(rowIndex);
      }
      return next;
    });
  };

  const toggleAllPreviewRows = (totalSampleRows: number) => {
    setExcludedRows((prev) => {
      if (prev.size === 0) {
        const all = new Set<number>();
        for (let i = 0; i < totalSampleRows; i += 1) {
          all.add(i);
        }
        return all;
      }
      return new Set();
    });
  };

  const handleExecuteImport = async (e: FormEvent) => {
    e.preventDefault();
    if (!importPath || !importPreview) {
      onError("Seleziona prima un file da importare.");
      return;
    }
    if (!importAccountId) {
      onError("Seleziona il conto di destinazione.");
      return;
    }
    if (dateFrom && dateTo && dateFrom > dateTo) {
      onError(
        "La data di inizio periodo non può essere successiva alla data di fine."
      );
      return;
    }

    const mapping: ImportColumnMapping = {
      date_col: dateCol,
      payee_col: payeeCol,
      income_col: incomeCol >= 0 ? incomeCol : null,
      expense_col: expenseCol >= 0 ? expenseCol : null,
      notes_col: notesCol >= 0 ? notesCol : null,
      category_col: categoryCol >= 0 ? categoryCol : null,
    };

    const validationError = validateImportMapping(mapping);
    if (validationError) {
      onError(validationError);
      return;
    }

    const isPdfFormat = importPreview.format.toLowerCase() === "pdf";
    const excludedList = isPdfFormat
      ? Array.from(excludedRows).sort((a, b) => a - b)
      : null;

    setImporting(true);
    setImportResult(null);
    try {
      const res = await moneyApi.executeImport({
        file_path: importPath,
        account_id: importAccountId,
        delimiter: csvDelimiter ?? importPreview.delimiter,
        sheet_name: importPreview.selected_sheet,
        has_header: hasHeader,
        mapping,
        date_from: dateFrom ? dateFrom : null,
        date_to: dateTo ? dateTo : null,
        excluded_row_indices:
          excludedList && excludedList.length > 0 ? excludedList : null,
      });
      setImportResult(res);
      onDataChanged(
        `Importazione completata: ${res.imported_count} movimenti importati.`
      );
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setImporting(false);
    }
  };

  const toggleExportColumn = (col: ExportColumnKey) => {
    setExportColumns((prev) =>
      prev.includes(col) ? prev.filter((c) => c !== col) : [...prev, col]
    );
  };

  const handleExport = async (format: "xlsx" | "csv") => {
    if (exportColumns.length === 0) {
      onError("Seleziona almeno una colonna da esportare.");
      return;
    }
    setExporting(true);
    try {
      const outPath = await moneyApi.pickExportFile(format);
      if (!outPath) return;
      const res =
        format === "xlsx"
          ? await moneyApi.exportXlsx(outPath, exportAccountId, exportColumns)
          : await moneyApi.exportCsv(
              outPath,
              null,
              exportAccountId,
              exportColumns
            );
      setLastExport(res);
      onDataChanged(
        `Esportazione ${format.toUpperCase()} completata (${res.rows_exported} righe).`
      );
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setExporting(false);
    }
  };

  return (
    <>
      <ImportWizardCard
        accounts={accounts}
        importPath={importPath}
        importPreview={importPreview}
        loadingPreview={loadingPreview}
        csvDelimiter={csvDelimiter}
        importAccountId={importAccountId}
        hasHeader={hasHeader}
        dateCol={dateCol}
        payeeCol={payeeCol}
        incomeCol={incomeCol}
        expenseCol={expenseCol}
        notesCol={notesCol}
        categoryCol={categoryCol}
        periodKind={periodKind}
        dateFrom={dateFrom}
        dateTo={dateTo}
        excludedRows={excludedRows}
        importing={importing}
        importResult={importResult}
        onPickFile={handlePickImportFile}
        onSheetChange={handleSheetChange}
        onDelimiterChange={handleDelimiterChange}
        onAccountChange={setImportAccountId}
        onHasHeaderChange={setHasHeader}
        onDateColChange={setDateCol}
        onPayeeColChange={setPayeeCol}
        onIncomeColChange={setIncomeCol}
        onExpenseColChange={setExpenseCol}
        onNotesColChange={setNotesCol}
        onCategoryColChange={setCategoryCol}
        onPeriodKindChange={handlePeriodKindChange}
        onDateFromChange={handleDateFromChange}
        onDateToChange={handleDateToChange}
        onToggleRow={toggleExcludedRow}
        onToggleAllRows={toggleAllPreviewRows}
        onSubmit={handleExecuteImport}
      />

      <ExportDataCard
        accounts={accounts}
        exportAccountId={exportAccountId}
        exportColumns={exportColumns}
        exporting={exporting}
        lastExport={lastExport}
        onExportAccountChange={setExportAccountId}
        onToggleColumn={toggleExportColumn}
        onSelectAllColumns={() => setExportColumns(ALL_EXPORT_COLS)}
        onSelectEssentialColumns={() => setExportColumns(ESSENTIAL_EXPORT_COLS)}
        onExport={handleExport}
      />
    </>
  );
}
