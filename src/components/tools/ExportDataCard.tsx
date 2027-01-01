import {
  AlertTriangle,
  CheckCircle2,
  Download,
  FileSpreadsheet,
} from "lucide-react";
import { Account, ExportColumnKey, ExportResult } from "../../types/money";

interface ExportDataCardProps {
  accounts: Account[];
  exportAccountId: number | null;
  exportColumns: ExportColumnKey[];
  exporting: boolean;
  lastExport: ExportResult | null;
  onExportAccountChange: (accountId: number | null) => void;
  onToggleColumn: (col: ExportColumnKey) => void;
  onSelectAllColumns: () => void;
  onSelectEssentialColumns: () => void;
  onExport: (format: "xlsx" | "csv") => void;
}

const EXPORT_COLUMNS: { key: ExportColumnKey; label: string }[] = [
  { key: "date", label: "Data" },
  { key: "account", label: "Conto" },
  { key: "payee", label: "Beneficiario" },
  { key: "category", label: "Categoria" },
  { key: "status", label: "Stato" },
  { key: "amount", label: "Importo" },
  { key: "balance", label: "Rimanenza" },
];

export function ExportDataCard({
  accounts,
  exportAccountId,
  exportColumns,
  exporting,
  lastExport,
  onExportAccountChange,
  onToggleColumn,
  onSelectAllColumns,
  onSelectEssentialColumns,
  onExport,
}: ExportDataCardProps) {
  return (
    <div className="card">
      <div className="card-header">
        <span className="card-title">
          <FileSpreadsheet size={16} />
          Esportazione Dati (Excel &amp; CSV)
        </span>
      </div>
      <div className="card-body stack-sm">
        <div className="alert alert-warning">
          <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: 1 }} />
          <span>
            <strong>Avviso di sicurezza:</strong> i file esportati in formato{" "}
            <code>.xlsx</code> o <code>.csv</code>{" "}
            <strong>NON sono cifrati</strong>. Conservali in una cartella
            protetta o eliminali dopo l&apos;uso.
          </span>
        </div>

        <div className="form-grid-2">
          <div className="field">
            <label htmlFor="export-acc">Conto da esportare</label>
            <select
              id="export-acc"
              className="select"
              value={exportAccountId ?? ""}
              onChange={(e) =>
                onExportAccountChange(
                  e.target.value ? Number(e.target.value) : null
                )
              }
            >
              <option value="">Tutti i conti</option>
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name} ({a.currency})
                </option>
              ))}
            </select>
          </div>

          <div className="field">
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
              }}
            >
              <label>Colonne da esportare</label>
              <div style={{ display: "flex", gap: 6 }}>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={onSelectAllColumns}
                >
                  Tutte
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={onSelectEssentialColumns}
                >
                  Essenziale
                </button>
              </div>
            </div>
            <div
              style={{
                display: "flex",
                flexWrap: "wrap",
                gap: 10,
                padding: "8px 10px",
                border: "1px solid var(--border)",
                borderRadius: "var(--radius-sm)",
                background: "var(--bg-subtle)",
              }}
            >
              {EXPORT_COLUMNS.map((col) => (
                <label
                  key={col.key}
                  style={{
                    display: "inline-flex",
                    alignItems: "center",
                    gap: 5,
                    fontSize: 12,
                    cursor: "pointer",
                  }}
                >
                  <input
                    type="checkbox"
                    checked={exportColumns.includes(col.key)}
                    onChange={() => onToggleColumn(col.key)}
                  />
                  {col.label}
                </label>
              ))}
            </div>
          </div>
        </div>

        <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
          <button
            type="button"
            className="btn btn-primary"
            disabled={exporting}
            onClick={() => onExport("xlsx")}
          >
            <Download size={14} />
            Esporta Excel (.xlsx)
          </button>
          <button
            type="button"
            className="btn"
            disabled={exporting}
            onClick={() => onExport("csv")}
          >
            <Download size={14} />
            Esporta CSV (.csv)
          </button>
        </div>

        {lastExport && (
          <div className="alert alert-success">
            <CheckCircle2 size={15} />
            <span>
              Esportate {lastExport.rows_exported} righe in{" "}
              <code>{lastExport.path}</code>
            </span>
          </div>
        )}
      </div>
    </div>
  );
}
