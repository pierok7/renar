import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowLeftRight,
  CheckCircle2,
  Circle,
  Clock,
  Edit2,
  Plus,
  Printer,
  RotateCcw,
  Search,
  Trash2,
  X,
} from "lucide-react";
import {
  Account,
  Category,
  ExportColumnKey,
  moneyApi,
  Transaction,
  TransactionFilter,
  TransactionStatus,
} from "../types/money";
import {
  extractErrorMessage,
  formatCurrency,
  formatDateIt,
  STATUS_LABELS,
  todayIso,
} from "../utils/format";
import {
  computePrintRowsWithBalance,
  computeTotalsByCurrency,
  fetchAllTransactions,
  resolvePrintSourceTransactions,
} from "../utils/ledger";
import { printCurrentView } from "../utils/print";

interface LedgerViewProps {
  accounts: Account[];
  categories: Category[];
  refreshToken: number;
  selectedAccountId: number | null;
  onSelectAccountId: (id: number | null) => void;
  onNewTransaction: (accountId?: number | null) => void;
  onEditTransaction: (tx: Transaction) => void;
  onNewTransfer: () => void;
  onDataChanged: (msg?: string) => void;
  onError: (msg: string) => void;
}

const NEXT_STATUS: Record<TransactionStatus, TransactionStatus> = {
  unverified: "verified",
  verified: "reconciled",
  reconciled: "unverified",
};

const PRINT_COLUMNS: { key: ExportColumnKey; label: string }[] = [
  { key: "date", label: "Data" },
  { key: "account", label: "Conto" },
  { key: "payee", label: "Beneficiario" },
  { key: "category", label: "Categoria" },
  { key: "status", label: "Stato" },
  { key: "amount", label: "Importo" },
  { key: "balance", label: "Rimanenza" },
];

const ALL_PRINT_COLS: ExportColumnKey[] = [
  "date",
  "account",
  "payee",
  "category",
  "status",
  "amount",
  "balance",
];

const ESSENTIAL_PRINT_COLS: ExportColumnKey[] = [
  "date",
  "payee",
  "amount",
  "balance",
];

export function LedgerView({
  accounts,
  categories,
  refreshToken,
  selectedAccountId,
  onSelectAccountId,
  onNewTransaction,
  onEditTransaction,
  onNewTransfer,
  onDataChanged,
  onError,
}: LedgerViewProps) {
  const [search, setSearch] = useState("");
  const [statusFilter, setStatusFilter] = useState<TransactionStatus | "">("");
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");
  const [transactions, setTransactions] = useState<Transaction[]>([]);
  const [loading, setLoading] = useState(true);

  // Print modal & sheet state
  const [printModalOpen, setPrintModalOpen] = useState(false);
  const [printAccountId, setPrintAccountId] = useState<number | null>(selectedAccountId);
  const [printColumns, setPrintColumns] = useState<ExportColumnKey[]>(ALL_PRINT_COLS);
  const [printTitle, setPrintTitle] = useState("Registro Movimenti");
  const [printTitleCustom, setPrintTitleCustom] = useState(false);
  const [printTransactions, setPrintTransactions] = useState<Transaction[]>([]);
  const [printLoaded, setPrintLoaded] = useState(false);
  const [printBusy, setPrintBusy] = useState(false);
  const printTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (printTimerRef.current !== null) {
        window.clearTimeout(printTimerRef.current);
        printTimerRef.current = null;
      }
    };
  }, []);

  const accountMap = useMemo(() => {
    const map = new Map<number, Account>();
    accounts.forEach((a) => map.set(a.id, a));
    return map;
  }, [accounts]);

  const categoryMap = useMemo(() => {
    const map = new Map<number, Category>();
    categories.forEach((c) => map.set(c.id, c));
    return map;
  }, [categories]);

  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      setLoading(true);
      try {
        const filter: TransactionFilter = {
          account_id: selectedAccountId ?? null,
          status: statusFilter || null,
          start_date: startDate || null,
          end_date: endDate || null,
          search: search.trim() || null,
          limit: 500,
        };
        const rows = await moneyApi.listTransactions(filter);
        if (!cancelled) setTransactions(rows);
      } catch (err) {
        if (!cancelled) onError(extractErrorMessage(err));
      } finally {
        if (!cancelled) setLoading(false);
      }
    };
    load();
    return () => {
      cancelled = true;
    };
  }, [
    selectedAccountId,
    statusFilter,
    startDate,
    endDate,
    search,
    refreshToken,
    onError,
  ]);

  const handleCycleStatus = async (tx: Transaction) => {
    const next = NEXT_STATUS[tx.status];
    try {
      await moneyApi.setTransactionStatus(tx.id, next);
      onDataChanged(`Stato impostato su "${STATUS_LABELS[next]}".`);
    } catch (err) {
      onError(extractErrorMessage(err));
    }
  };

  const handleDelete = async (tx: Transaction) => {
    if (
      !window.confirm(
        `Eliminare il movimento "${tx.payee}" del ${formatDateIt(tx.date)}?`
      )
    ) {
      return;
    }
    try {
      await moneyApi.deleteTransaction(tx.id);
      onDataChanged("Movimento eliminato.");
    } catch (err) {
      onError(extractErrorMessage(err));
    }
  };

  const resetFilters = () => {
    onSelectAccountId(null);
    setSearch("");
    setStatusFilter("");
    setStartDate("");
    setEndDate("");
  };

  const totalsByCurrency = useMemo(
    () => computeTotalsByCurrency(transactions, accountMap),
    [transactions, accountMap]
  );

  const openPrintModal = () => {
    const acc = selectedAccountId != null ? accountMap.get(selectedAccountId) : undefined;
    setPrintAccountId(selectedAccountId);
    setPrintTitle(acc ? `Registro Movimenti - ${acc.name}` : "Registro Movimenti");
    setPrintTitleCustom(false);
    setPrintModalOpen(true);
  };

  const handlePrintAccountChange = (nextAccId: number | null) => {
    setPrintAccountId(nextAccId);
    if (!printTitleCustom) {
      const acc = nextAccId != null ? accountMap.get(nextAccId) : undefined;
      setPrintTitle(acc ? `Registro Movimenti - ${acc.name}` : "Registro Movimenti");
    }
  };

  const togglePrintColumn = (col: ExportColumnKey) => {
    setPrintColumns((prev) =>
      prev.includes(col) ? prev.filter((c) => c !== col) : [...prev, col]
    );
  };

  const handleExecutePrint = async () => {
    if (printColumns.length === 0) {
      onError("Seleziona almeno una colonna da stampare.");
      return;
    }
    setPrintBusy(true);
    try {
      const rows = await fetchAllTransactions(
        (filter) => moneyApi.listTransactions(filter),
        { account_id: printAccountId ?? null }
      );
      setPrintTransactions(rows);
      setPrintLoaded(true);
      setPrintModalOpen(false);
      if (printTimerRef.current !== null) {
        window.clearTimeout(printTimerRef.current);
      }
      printTimerRef.current = window.setTimeout(() => {
        printTimerRef.current = null;
        printCurrentView(onError);
      }, 120);
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setPrintBusy(false);
    }
  };

  // Compute chronological running balance ("Rimanenza") per transaction
  // Uses explicit printLoaded flag so 0-row print queries never fall back to stale rows (`MEDIO-8`)
  const printRowsWithBalance = useMemo(() => {
    const source = resolvePrintSourceTransactions(
      printLoaded,
      printTransactions,
      transactions
    );
    return computePrintRowsWithBalance(source, accounts);
  }, [printLoaded, printTransactions, transactions, accounts]);

  const printSelectedAccount =
    printAccountId != null ? accountMap.get(printAccountId) : undefined;

  const renderStatusIcon = (st: TransactionStatus) => {
    if (st === "reconciled") return <CheckCircle2 size={12} />;
    if (st === "verified") return <Clock size={12} />;
    return <Circle size={12} />;
  };

  return (
    <div className="stack-md">
      <div className="no-print stack-md">
      <div className="filter-bar">
        <div className="filter-item" style={{ minWidth: 180 }}>
          <label htmlFor="led-acc">Conto</label>
          <select
            id="led-acc"
            className="select"
            value={selectedAccountId ?? ""}
            onChange={(e) =>
              onSelectAccountId(e.target.value ? Number(e.target.value) : null)
            }
          >
            <option value="">Tutti i conti</option>
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
                {a.is_archived ? " (Archiviato)" : ""}
              </option>
            ))}
          </select>
        </div>

        <div className="filter-item" style={{ flex: 1, minWidth: 180 }}>
          <label htmlFor="led-search">Cerca beneficiario / note</label>
          <div style={{ position: "relative" }}>
            <Search
              size={14}
              style={{
                position: "absolute",
                left: 10,
                top: "50%",
                transform: "translateY(-50%)",
                color: "var(--text-muted)",
              }}
            />
            <input
              id="led-search"
              className="input"
              style={{ paddingLeft: 30 }}
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Cerca..."
            />
          </div>
        </div>

        <div className="filter-item">
          <label htmlFor="led-status">Stato</label>
          <select
            id="led-status"
            className="select"
            value={statusFilter}
            onChange={(e) =>
              setStatusFilter(e.target.value as TransactionStatus | "")
            }
          >
            <option value="">Tutti</option>
            <option value="unverified">Da verificare</option>
            <option value="verified">Verificato</option>
            <option value="reconciled">Riconciliato</option>
          </select>
        </div>

        <div className="filter-item">
          <label htmlFor="led-start">Dal</label>
          <input
            id="led-start"
            className="input"
            type="date"
            value={startDate}
            onChange={(e) => setStartDate(e.target.value)}
          />
        </div>

        <div className="filter-item">
          <label htmlFor="led-end">Al</label>
          <input
            id="led-end"
            className="input"
            type="date"
            value={endDate}
            onChange={(e) => setEndDate(e.target.value)}
          />
        </div>

        <button type="button" className="btn" onClick={resetFilters}>
          <RotateCcw size={14} />
          Azzera
        </button>

        <div style={{ marginLeft: "auto", display: "flex", gap: 8 }}>
          <button type="button" className="btn" onClick={openPrintModal}>
            <Printer size={14} />
            Stampa...
          </button>
          <button type="button" className="btn btn-secondary" onClick={onNewTransfer}>
            <ArrowLeftRight size={14} />
            Giroconto
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => onNewTransaction(selectedAccountId)}
          >
            <Plus size={14} />
            Nuovo Movimento
          </button>
        </div>
      </div>

      <div className="card">
        <div className="card-header">
          <span className="card-title">
            Registro Movimenti ({transactions.length})
          </span>
          <span
            className="text-secondary"
            style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}
          >
            Totale filtrato:
            {totalsByCurrency.length === 0 ? (
              <strong className="num">{formatCurrency(0, "EUR")}</strong>
            ) : (
              totalsByCurrency.map((tot) => (
                <strong
                  key={tot.currency}
                  className={`num ${
                    tot.total_balance_cents >= 0 ? "text-income" : "text-expense"
                  }`}
                >
                  {formatCurrency(tot.total_balance_cents, tot.currency)}
                </strong>
              ))
            )}
          </span>
        </div>

        <div className="table-wrap">
          {loading && transactions.length === 0 ? (
            <div className="empty-state">Caricamento movimenti...</div>
          ) : transactions.length === 0 ? (
            <div className="empty-state">
              Nessun movimento corrisponde ai filtri selezionati.
            </div>
          ) : (
            <table className="ledger-table">
              <thead>
                <tr>
                  <th>Data</th>
                  <th>Conto</th>
                  <th>Beneficiario &amp; Note</th>
                  <th>Categoria</th>
                  <th>Stato</th>
                  <th className="right">Importo</th>
                  <th className="right">Azioni</th>
                </tr>
              </thead>
              <tbody>
                {transactions.map((tx) => {
                  const acc = accountMap.get(tx.account_id);
                  const cat =
                    tx.category_id != null
                      ? categoryMap.get(tx.category_id)
                      : undefined;
                  return (
                    <tr key={tx.id}>
                      <td className="num" style={{ whiteSpace: "nowrap" }}>
                        {formatDateIt(tx.date)}
                      </td>
                      <td>{acc?.name ?? `Conto #${tx.account_id}`}</td>
                      <td>
                        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                          <span style={{ fontWeight: 600 }}>{tx.payee}</span>
                          {tx.transfer_peer_id != null && (
                            <span className="badge badge-neutral">
                              <ArrowLeftRight size={10} />
                              Giroconto
                            </span>
                          )}
                        </div>
                        {tx.notes && (
                          <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
                            {tx.notes}
                          </div>
                        )}
                      </td>
                      <td>
                        {cat ? (
                          <span className="badge badge-neutral">{cat.name}</span>
                        ) : (
                          <span className="text-muted">—</span>
                        )}
                      </td>
                      <td>
                        <button
                          type="button"
                          className="status-btn"
                          title="Clicca per cambiare stato di riconciliazione"
                          onClick={() => handleCycleStatus(tx)}
                        >
                          <span className={`badge badge-${tx.status}`}>
                            {renderStatusIcon(tx.status)}
                            {STATUS_LABELS[tx.status]}
                          </span>
                        </button>
                      </td>
                      <td
                        className={`right num ${
                          tx.amount_cents >= 0 ? "text-income" : "text-expense"
                        }`}
                        style={{ fontWeight: 700, whiteSpace: "nowrap" }}
                      >
                        {formatCurrency(tx.amount_cents, acc?.currency ?? "EUR")}
                      </td>
                      <td className="right">
                        <div style={{ display: "inline-flex", gap: 4 }}>
                          <button
                            type="button"
                            className="btn-icon"
                            title="Modifica"
                            onClick={() => onEditTransaction(tx)}
                          >
                            <Edit2 size={14} />
                          </button>
                          <button
                            type="button"
                            className="btn-icon danger"
                            title="Elimina"
                            onClick={() => handleDelete(tx)}
                          >
                            <Trash2 size={14} />
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </div>
      </div>

      {/* Print-only clean ledger sheet */}
      <div className="print-only-sheet">
        <div className="print-sheet-header">
          <div>
            <h1 className="print-sheet-title">{printTitle || "Registro Movimenti"}</h1>
            <div className="print-sheet-meta">
              {printSelectedAccount ? (
                <>
                  <span>
                    Conto: <strong>{printSelectedAccount.name}</strong> ({printSelectedAccount.currency})
                  </span>
                  {printSelectedAccount.account_number && (
                    <span> • N° / IBAN: <strong>{printSelectedAccount.account_number}</strong></span>
                  )}
                </>
              ) : (
                <span>Conti: <strong>Tutti i conti</strong></span>
              )}
            </div>
          </div>
          <div className="print-sheet-date">
            Stampato il {formatDateIt(todayIso())} • {printRowsWithBalance.length} movimenti
          </div>
        </div>

        <table className="print-ledger-table">
          <thead>
            <tr>
              {printColumns.includes("date") && <th>Data</th>}
              {printColumns.includes("account") && <th>Conto</th>}
              {printColumns.includes("payee") && <th>Beneficiario</th>}
              {printColumns.includes("category") && <th>Categoria</th>}
              {printColumns.includes("status") && <th>Stato</th>}
              {printColumns.includes("amount") && <th className="right">Importo</th>}
              {printColumns.includes("balance") && <th className="right">Rimanenza</th>}
            </tr>
          </thead>
          <tbody>
            {printRowsWithBalance.map(({ tx, balance_cents }) => {
              const acc = accountMap.get(tx.account_id);
              const cur = acc?.currency ?? "EUR";
              const cat = tx.category_id != null ? categoryMap.get(tx.category_id) : undefined;
              return (
                <tr key={tx.id}>
                  {printColumns.includes("date") && (
                    <td className="num" style={{ whiteSpace: "nowrap" }}>
                      {formatDateIt(tx.date)}
                    </td>
                  )}
                  {printColumns.includes("account") && (
                    <td>{acc?.name ?? `Conto #${tx.account_id}`}</td>
                  )}
                  {printColumns.includes("payee") && (
                    <td>
                      <strong>{tx.payee}</strong>
                      {tx.notes ? ` — ${tx.notes}` : ""}
                    </td>
                  )}
                  {printColumns.includes("category") && (
                    <td>{cat?.name ?? "—"}</td>
                  )}
                  {printColumns.includes("status") && (
                    <td>{STATUS_LABELS[tx.status]}</td>
                  )}
                  {printColumns.includes("amount") && (
                    <td className="right num" style={{ whiteSpace: "nowrap", fontWeight: 600 }}>
                      {formatCurrency(tx.amount_cents, cur)}
                    </td>
                  )}
                  {printColumns.includes("balance") && (
                    <td className="right num" style={{ whiteSpace: "nowrap" }}>
                      {formatCurrency(balance_cents, cur)}
                    </td>
                  )}
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      {/* Print Options Modal */}
      {printModalOpen && (
        <div className="modal-backdrop no-print" onClick={() => setPrintModalOpen(false)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <h3>Opzioni di Stampa — Registro Movimenti</h3>
              <button
                type="button"
                className="btn-icon"
                onClick={() => setPrintModalOpen(false)}
                aria-label="Chiudi"
              >
                <X size={18} />
              </button>
            </div>
            <div className="modal-body">
              <div className="field">
                <label htmlFor="print-account">Conto da stampare</label>
                <select
                  id="print-account"
                  className="select"
                  value={printAccountId ?? ""}
                  onChange={(e) =>
                    handlePrintAccountChange(
                      e.target.value ? Number(e.target.value) : null
                    )
                  }
                >
                  <option value="">Tutti i conti</option>
                  {accounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.name} ({a.currency})
                      {a.account_number ? ` — ${a.account_number}` : ""}
                    </option>
                  ))}
                </select>
              </div>

              <div className="field">
                <label htmlFor="print-title">Titolo stampa</label>
                <input
                  id="print-title"
                  className="input"
                  type="text"
                  value={printTitle}
                  onChange={(e) => {
                    setPrintTitle(e.target.value);
                    setPrintTitleCustom(true);
                  }}
                  placeholder="Registro Movimenti"
                />
              </div>

              <div className="field">
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <label>Colonne da stampare</label>
                  <div style={{ display: "flex", gap: 6 }}>
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => setPrintColumns(ALL_PRINT_COLS)}
                    >
                      Completo
                    </button>
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={() => setPrintColumns(ESSENTIAL_PRINT_COLS)}
                    >
                      Essenziale
                    </button>
                  </div>
                </div>
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
                    gap: 8,
                    padding: 10,
                    border: "1px solid var(--border)",
                    borderRadius: "var(--radius-sm)",
                    background: "var(--bg-subtle)",
                  }}
                >
                  {PRINT_COLUMNS.map((col) => (
                    <label
                      key={col.key}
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
                        checked={printColumns.includes(col.key)}
                        onChange={() => togglePrintColumn(col.key)}
                      />
                      {col.label}
                    </label>
                  ))}
                </div>
              </div>
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn"
                onClick={() => setPrintModalOpen(false)}
                disabled={printBusy}
              >
                Annulla
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={handleExecutePrint}
                disabled={printBusy}
              >
                <Printer size={14} />
                {printBusy ? "Preparazione..." : "Stampa"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
