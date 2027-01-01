import { useEffect, useState } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";

const PDF_PREVIEW_PAGE_SIZE = 50;
const NON_PDF_PREVIEW_LIMIT = 5;

interface ImportPreviewTableProps {
  headers: string[];
  sampleRows: string[][];
  isPdf: boolean;
  hasHeader: boolean;
  totalRows: number;
  excludedRows: Set<number>;
  onToggleRow: (originalIndex: number) => void;
  onToggleAllRows: (totalSampleRows: number) => void;
}

export function ImportPreviewTable({
  headers,
  sampleRows,
  isPdf,
  hasHeader,
  totalRows,
  excludedRows,
  onToggleRow,
  onToggleAllRows,
}: ImportPreviewTableProps) {
  const [page, setPage] = useState(0);

  useEffect(() => {
    setPage(0);
  }, [sampleRows]);

  const effectiveRows =
    !isPdf && !hasHeader ? [headers, ...sampleRows] : sampleRows;

  if (effectiveRows.length === 0) {
    return null;
  }

  const totalPages = isPdf
    ? Math.max(1, Math.ceil(effectiveRows.length / PDF_PREVIEW_PAGE_SIZE))
    : 1;
  const safePage = Math.min(page, totalPages - 1);
  const pageStart = isPdf ? safePage * PDF_PREVIEW_PAGE_SIZE : 0;
  const pageEnd = isPdf
    ? Math.min(pageStart + PDF_PREVIEW_PAGE_SIZE, effectiveRows.length)
    : Math.min(NON_PDF_PREVIEW_LIMIT, effectiveRows.length);
  const visibleRows = effectiveRows.slice(pageStart, pageEnd);

  const allRowsSelected = sampleRows.length > 0 && excludedRows.size === 0;
  const estimatedTotal = !isPdf && !hasHeader ? totalRows + 1 : totalRows;

  const displayHeaders =
    !isPdf && !hasHeader
      ? headers.map((_, i) => `Colonna ${i + 1}`)
      : headers.map((h, i) => h || `Colonna ${i + 1}`);

  return (
    <div className="stack-sm">
      {isPdf ? (
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            flexWrap: "wrap",
            gap: 8,
            fontSize: 12,
          }}
          className="text-secondary"
        >
          <span>
            Anteprima interattiva PDF: deseleziona eventuali righe non valide da
            escludere dall&apos;importazione.
          </span>
          <span>
            <strong>{sampleRows.length - excludedRows.size}</strong> /{" "}
            {sampleRows.length} righe incluse
            {excludedRows.size > 0 ? ` (${excludedRows.size} escluse)` : ""}
          </span>
        </div>
      ) : (
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            flexWrap: "wrap",
            gap: 8,
            fontSize: 12,
          }}
          className="text-secondary"
        >
          <span>
            {!hasHeader
              ? "Modalità senza intestazione: la prima riga è trattata come dato e le colonne sono numerate genericamente."
              : "Anteprima delle prime righe rilevate:"}
          </span>
          {estimatedTotal > visibleRows.length && (
            <span>
              Mostrate prime <strong>{visibleRows.length}</strong> righe su{" "}
              {estimatedTotal}
            </span>
          )}
        </div>
      )}

      <div className="table-wrap">
        <table className="ledger-table">
          <thead>
            <tr>
              {isPdf && (
                <th style={{ width: 38, textAlign: "center" }}>
                  <input
                    type="checkbox"
                    aria-label="Includi o escludi tutte le righe"
                    checked={allRowsSelected}
                    onChange={() => onToggleAllRows(sampleRows.length)}
                  />
                </th>
              )}
              {displayHeaders.map((label, i) => (
                <th key={i}>{label}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {visibleRows.map((row, localIdx) => {
              const originalIdx = pageStart + localIdx;
              const isExcluded = isPdf && excludedRows.has(originalIdx);
              return (
                <tr
                  key={originalIdx}
                  style={
                    isExcluded
                      ? { opacity: 0.45, textDecoration: "line-through" }
                      : undefined
                  }
                >
                  {isPdf && (
                    <td style={{ textAlign: "center" }}>
                      <input
                        type="checkbox"
                        aria-label={`Includi riga ${originalIdx + 1}`}
                        checked={!isExcluded}
                        onChange={() => onToggleRow(originalIdx)}
                      />
                    </td>
                  )}
                  {displayHeaders.map((_, cIdx) => (
                    <td key={cIdx}>{row[cIdx] ?? ""}</td>
                  ))}
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      {isPdf && totalPages > 1 && (
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            flexWrap: "wrap",
            gap: 8,
            fontSize: 12,
          }}
        >
          <span className="text-secondary">
            Pagina <strong>{safePage + 1}</strong> di{" "}
            <strong>{totalPages}</strong> (righe {pageStart + 1}–{pageEnd} di{" "}
            {effectiveRows.length})
          </span>
          <div style={{ display: "flex", gap: 6 }}>
            <button
              type="button"
              className="btn btn-sm"
              disabled={safePage === 0}
              onClick={() => setPage((p) => Math.max(0, p - 1))}
            >
              <ChevronLeft size={14} />
              Precedente
            </button>
            <button
              type="button"
              className="btn btn-sm"
              disabled={safePage >= totalPages - 1}
              onClick={() => setPage((p) => Math.min(totalPages - 1, p + 1))}
            >
              Successiva
              <ChevronRight size={14} />
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
