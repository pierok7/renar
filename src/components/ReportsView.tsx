import { useEffect, useMemo, useState } from "react";
import { BarChart3, LineChart, PieChart, Printer } from "lucide-react";
import {
  Account,
  BalanceHistoryPoint,
  CategoryExpenseItem,
  MonthlyCashflowPoint,
  moneyApi,
} from "../types/money";
import {
  extractErrorMessage,
  formatCurrency,
  formatDateIt,
  formatMonthIt,
  monthStartIso,
  todayIso,
} from "../utils/format";
import { getActiveCurrencies } from "../utils/ledger";
import { printCurrentView } from "../utils/print";

interface ReportsViewProps {
  accounts: Account[];
  refreshToken: number;
  onError: (msg: string) => void;
}

const PIE_COLORS = [
  "#0f766e",
  "#1d4ed8",
  "#d97706",
  "#b91c1c",
  "#7c3aed",
  "#0891b2",
  "#4d7c0f",
  "#be185d",
  "#475569",
];

export function ReportsView({
  accounts,
  refreshToken,
  onError,
}: ReportsViewProps) {
  const availableCurrencies = useMemo(
    () => getActiveCurrencies(accounts),
    [accounts]
  );
  const [selectedCurrency, setSelectedCurrency] = useState<string>(
    availableCurrencies[0] ?? "EUR"
  );

  useEffect(() => {
    if (!availableCurrencies.includes(selectedCurrency)) {
      setSelectedCurrency(availableCurrencies[0] ?? "EUR");
    }
  }, [availableCurrencies, selectedCurrency]);

  const [cashflow, setCashflow] = useState<MonthlyCashflowPoint[]>([]);
  const [catStart, setCatStart] = useState(monthStartIso(0));
  const [catEnd, setCatEnd] = useState(todayIso());
  const [categoryExpenses, setCategoryExpenses] = useState<
    CategoryExpenseItem[]
  >([]);

  const [balAccountId, setBalAccountId] = useState<number | null>(null);
  const [balStart, setBalStart] = useState(monthStartIso(5));
  const [balEnd, setBalEnd] = useState(todayIso());
  const [balanceHistory, setBalanceHistory] = useState<BalanceHistoryPoint[]>(
    []
  );

  const [hoveredCf, setHoveredCf] = useState<MonthlyCashflowPoint | null>(null);
  const [hoveredBalIdx, setHoveredBalIdx] = useState<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    moneyApi
      .getMonthlyCashflow(12, selectedCurrency)
      .then((res) => {
        if (!cancelled) setCashflow(res);
      })
      .catch((err) => {
        if (!cancelled) onError(extractErrorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, [refreshToken, selectedCurrency, onError]);

  useEffect(() => {
    let cancelled = false;
    moneyApi
      .getExpensesByCategory(catStart, catEnd, selectedCurrency)
      .then((res) => {
        if (!cancelled) setCategoryExpenses(res);
      })
      .catch((err) => {
        if (!cancelled) onError(extractErrorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, [catStart, catEnd, refreshToken, selectedCurrency, onError]);

  useEffect(() => {
    let cancelled = false;
    moneyApi
      .getBalanceHistory(balAccountId, balStart, balEnd, selectedCurrency)
      .then((res) => {
        if (!cancelled) setBalanceHistory(res);
      })
      .catch((err) => {
        if (!cancelled) onError(extractErrorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, [balAccountId, balStart, balEnd, refreshToken, selectedCurrency, onError]);

  // Cashflow SVG geometry
  const cfMax = useMemo(() => {
    let m = 100;
    for (const p of cashflow) {
      m = Math.max(m, p.income_cents, Math.abs(p.expense_cents));
    }
    return m;
  }, [cashflow]);

  const totalCatExpenses = useMemo(
    () =>
      categoryExpenses.reduce((acc, i) => acc + Math.abs(i.total_cents), 0),
    [categoryExpenses]
  );

  // Balance history SVG geometry
  const balBounds = useMemo(() => {
    if (balanceHistory.length === 0) return { min: 0, max: 100 };
    let min = balanceHistory[0].balance_cents;
    let max = balanceHistory[0].balance_cents;
    for (const p of balanceHistory) {
      if (p.balance_cents < min) min = p.balance_cents;
      if (p.balance_cents > max) max = p.balance_cents;
    }
    if (min === max) {
      min -= 100;
      max += 100;
    }
    return { min, max };
  }, [balanceHistory]);

  const selectedBalAccount = useMemo(
    () => accounts.find((a) => a.id === balAccountId) ?? null,
    [accounts, balAccountId]
  );
  const balCurrency = selectedBalAccount?.currency ?? selectedCurrency;

  return (
    <div className="stack-md">
      <div
        className="no-print"
        style={{
          display: "flex",
          justifyContent: "flex-end",
          alignItems: "center",
          gap: 10,
          flexWrap: "wrap",
        }}
      >
        {availableCurrencies.length > 1 && (
          <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
            <span className="text-secondary" style={{ fontSize: 12 }}>
              Valuta report:
            </span>
            <select
              className="select"
              style={{ width: 100 }}
              value={selectedCurrency}
              onChange={(e) => setSelectedCurrency(e.target.value)}
              aria-label="Valuta report"
            >
              {availableCurrencies.map((cur) => (
                <option key={cur} value={cur}>
                  {cur}
                </option>
              ))}
            </select>
          </div>
        )}
        <button
          type="button"
          className="btn btn-primary"
          onClick={() => printCurrentView(onError)}
        >
          <Printer size={14} />
          Stampa Report
        </button>
      </div>

      <div className="print-only-sheet print-report-header">
        <div className="print-sheet-header">
          <div>
            <h1 className="print-sheet-title">
              Renar — Report &amp; Grafici ({selectedCurrency})
            </h1>
            <div className="print-sheet-meta">
              Spese per categoria: {formatDateIt(catStart)} → {formatDateIt(catEnd)} •
              Andamento saldo:{" "}
              {selectedBalAccount
                ? `${selectedBalAccount.name} (${selectedBalAccount.currency})`
                : `Tutti i conti (${selectedCurrency})`}{" "}
              ({formatDateIt(balStart)} → {formatDateIt(balEnd)})
            </div>
          </div>
          <div className="print-sheet-date">
            Stampato il {formatDateIt(todayIso())}
          </div>
        </div>
      </div>

      {/* 1. Monthly Cashflow SVG Bar Chart */}
      <div className="card">
        <div className="card-header">
          <span className="card-title">
            <BarChart3 size={16} />
            Entrate vs Uscite (Ultimi 12 mesi)
          </span>
          <div style={{ display: "flex", gap: 14, fontSize: 12 }}>
            <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
              <span
                style={{
                  width: 10,
                  height: 10,
                  borderRadius: 2,
                  background: "#16a34a",
                  display: "inline-block",
                }}
              />
              Entrate
            </span>
            <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
              <span
                style={{
                  width: 10,
                  height: 10,
                  borderRadius: 2,
                  background: "#dc2626",
                  display: "inline-block",
                }}
              />
              Uscite
            </span>
          </div>
        </div>
        <div className="card-body">
          {cashflow.length === 0 ? (
            <div className="empty-state">Nessun dato disponibile per il periodo.</div>
          ) : (
            <div>
              {hoveredCf && (
                <div
                  style={{
                    marginBottom: 8,
                    padding: "6px 10px",
                    background: "var(--bg-subtle)",
                    border: "1px solid var(--border)",
                    borderRadius: "var(--radius-sm)",
                    fontSize: 12,
                    display: "flex",
                    gap: 16,
                  }}
                >
                  <strong>{formatMonthIt(hoveredCf.month)}</strong>
                  <span className="text-income num">
                    Entrate: {formatCurrency(hoveredCf.income_cents, selectedCurrency)}
                  </span>
                  <span className="text-expense num">
                    Uscite: {formatCurrency(Math.abs(hoveredCf.expense_cents), selectedCurrency)}
                  </span>
                  <span className="num">
                    Netto: <strong>{formatCurrency(hoveredCf.net_cents, selectedCurrency)}</strong>
                  </span>
                </div>
              )}
              <svg
                viewBox="0 0 760 240"
                style={{ width: "100%", height: 240, display: "block" }}
              >
                {[0, 0.25, 0.5, 0.75, 1].map((ratio) => {
                  const y = 20 + (1 - ratio) * 180;
                  const val = Math.round(cfMax * ratio);
                  return (
                    <g key={ratio}>
                      <line
                        x1={70}
                        y1={y}
                        x2={745}
                        y2={y}
                        stroke="#e2e8f0"
                        strokeDasharray={ratio === 0 ? undefined : "3 3"}
                      />
                      <text
                        x={64}
                        y={y + 4}
                        textAnchor="end"
                        fontSize={10}
                        fill="#64748b"
                      >
                        {formatCurrency(val, selectedCurrency)}
                      </text>
                    </g>
                  );
                })}
                {cashflow.map((p, idx) => {
                  const groupW = (745 - 75) / cashflow.length;
                  const xCenter = 75 + idx * groupW + groupW / 2;
                  const barW = Math.min(20, Math.max(8, groupW * 0.34));
                  const incH = (p.income_cents / cfMax) * 180;
                  const expH = (Math.abs(p.expense_cents) / cfMax) * 180;
                  return (
                    <g
                      key={p.month}
                      onMouseEnter={() => setHoveredCf(p)}
                      onMouseLeave={() => setHoveredCf(null)}
                      style={{ cursor: "pointer" }}
                    >
                      <rect
                        x={xCenter - barW - 1}
                        y={200 - incH}
                        width={barW}
                        height={Math.max(incH, 0)}
                        rx={2}
                        fill="#16a34a"
                      />
                      <rect
                        x={xCenter + 1}
                        y={200 - expH}
                        width={barW}
                        height={Math.max(expH, 0)}
                        rx={2}
                        fill="#dc2626"
                      />
                      <text
                        x={xCenter}
                        y={218}
                        textAnchor="middle"
                        fontSize={10}
                        fill="#475569"
                      >
                        {p.month.slice(2)}
                      </text>
                    </g>
                  );
                })}
              </svg>
            </div>
          )}
        </div>
      </div>

      {/* 2. Expenses by Category (SVG Donut + Table) */}
      <div className="card">
        <div className="card-header">
          <span className="card-title">
            <PieChart size={16} />
            Spese per Categoria
          </span>
          <div className="no-print" style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <input
              type="date"
              className="input"
              style={{ width: 140 }}
              value={catStart}
              onChange={(e) => setCatStart(e.target.value)}
            />
            <span className="text-muted">→</span>
            <input
              type="date"
              className="input"
              style={{ width: 140 }}
              value={catEnd}
              onChange={(e) => setCatEnd(e.target.value)}
            />
          </div>
        </div>
        <div className="card-body">
          {categoryExpenses.length === 0 ? (
            <div className="empty-state">
              Nessuna spesa registrata nell'intervallo selezionato.
            </div>
          ) : (
            <div className="dashboard-grid" style={{ alignItems: "center" }}>
              <div style={{ display: "flex", justifyContent: "center" }}>
                <svg viewBox="0 0 220 220" style={{ width: 220, height: 220 }}>
                  {(() => {
                    const r = 74;
                    const c = 2 * Math.PI * r;
                    let offset = 0;
                    return categoryExpenses.map((item, idx) => {
                      const val = Math.abs(item.total_cents);
                      const frac = totalCatExpenses > 0 ? val / totalCatExpenses : 0;
                      const dash = frac * c;
                      const seg = (
                        <circle
                          key={`${item.category_name}-${idx}`}
                          cx={110}
                          cy={110}
                          r={r}
                          fill="transparent"
                          stroke={PIE_COLORS[idx % PIE_COLORS.length]}
                          strokeWidth={30}
                          strokeDasharray={`${dash} ${c - dash}`}
                          strokeDashoffset={-offset}
                          transform="rotate(-90 110 110)"
                        />
                      );
                      offset += dash;
                      return seg;
                    });
                  })()}
                  <text
                    x={110}
                    y={104}
                    textAnchor="middle"
                    fontSize={11}
                    fill="#64748b"
                  >
                    Totale Spese
                  </text>
                  <text
                    x={110}
                    y={124}
                    textAnchor="middle"
                    fontSize={14}
                    fontWeight="bold"
                    fill="#0f172a"
                  >
                    {formatCurrency(totalCatExpenses, selectedCurrency)}
                  </text>
                </svg>
              </div>

              <div className="table-wrap">
                <table className="ledger-table">
                  <thead>
                    <tr>
                      <th>Categoria</th>
                      <th className="right">Quota</th>
                      <th className="right">Totale</th>
                    </tr>
                  </thead>
                  <tbody>
                    {categoryExpenses.map((item, idx) => (
                      <tr key={`${item.category_name}-${idx}`}>
                        <td>
                          <span
                            style={{
                              display: "inline-flex",
                              alignItems: "center",
                              gap: 8,
                            }}
                          >
                            <span
                              style={{
                                width: 10,
                                height: 10,
                                borderRadius: 2,
                                background: PIE_COLORS[idx % PIE_COLORS.length],
                                display: "inline-block",
                              }}
                            />
                            <strong>{item.category_name}</strong>
                          </span>
                        </td>
                        <td className="right num">
                          {item.percentage.toFixed(1)}%
                        </td>
                        <td className="right num text-expense" style={{ fontWeight: 600 }}>
                          {formatCurrency(Math.abs(item.total_cents), selectedCurrency)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </div>
      </div>

      {/* 3. Balance History SVG Line Chart */}
      <div className="card">
        <div className="card-header">
          <span className="card-title">
            <LineChart size={16} />
            Andamento Saldo nel Tempo
          </span>
          <div className="no-print" style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <select
              className="select"
              style={{ width: 180 }}
              value={balAccountId ?? ""}
              onChange={(e) =>
                setBalAccountId(e.target.value ? Number(e.target.value) : null)
              }
            >
              <option value="">Tutti i conti (Aggregato)</option>
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name}
                </option>
              ))}
            </select>
            <input
              type="date"
              className="input"
              style={{ width: 140 }}
              value={balStart}
              onChange={(e) => setBalStart(e.target.value)}
            />
            <span className="text-muted">→</span>
            <input
              type="date"
              className="input"
              style={{ width: 140 }}
              value={balEnd}
              onChange={(e) => setBalEnd(e.target.value)}
            />
          </div>
        </div>
        <div className="card-body">
          {balanceHistory.length === 0 ? (
            <div className="empty-state">
              Nessun punto storico disponibile per i parametri selezionati.
            </div>
          ) : (
            <div>
              {hoveredBalIdx != null && balanceHistory[hoveredBalIdx] && (
                <div
                  style={{
                    marginBottom: 8,
                    padding: "6px 10px",
                    background: "var(--bg-subtle)",
                    border: "1px solid var(--border)",
                    borderRadius: "var(--radius-sm)",
                    fontSize: 12,
                    display: "inline-flex",
                    gap: 12,
                  }}
                >
                  <span>Data: {formatDateIt(balanceHistory[hoveredBalIdx].date)}</span>
                  <strong className="num">
                    Saldo: {formatCurrency(balanceHistory[hoveredBalIdx].balance_cents, balCurrency)}
                  </strong>
                </div>
              )}
              <svg
                viewBox="0 0 760 230"
                style={{ width: "100%", height: 230, display: "block" }}
              >
                {[0, 0.5, 1].map((ratio) => {
                  const y = 20 + (1 - ratio) * 170;
                  const val = Math.round(
                    balBounds.min + (balBounds.max - balBounds.min) * ratio
                  );
                  return (
                    <g key={ratio}>
                      <line
                        x1={78}
                        y1={y}
                        x2={745}
                        y2={y}
                        stroke="#e2e8f0"
                        strokeDasharray="3 3"
                      />
                      <text
                        x={72}
                        y={y + 4}
                        textAnchor="end"
                        fontSize={10}
                        fill="#64748b"
                      >
                        {formatCurrency(val, balCurrency)}
                      </text>
                    </g>
                  );
                })}
                {(() => {
                  const span = balBounds.max - balBounds.min || 1;
                  const pts = balanceHistory.map((p, i) => {
                    const x =
                      balanceHistory.length === 1
                        ? 410
                        : 85 + (i / (balanceHistory.length - 1)) * 650;
                    const y = 190 - ((p.balance_cents - balBounds.min) / span) * 170;
                    return { x, y, p, i };
                  });
                  const polyPoints = pts.map((pt) => `${pt.x},${pt.y}`).join(" ");
                  const areaPoints = `85,190 ${polyPoints} ${
                    pts[pts.length - 1].x
                  },190`;
                  return (
                    <>
                      <polygon
                        points={areaPoints}
                        fill="rgba(15, 118, 110, 0.12)"
                      />
                      <polyline
                        fill="none"
                        stroke="#0f766e"
                        strokeWidth={2.5}
                        points={polyPoints}
                      />
                      {pts.map((pt) => (
                        <circle
                          key={pt.i}
                          cx={pt.x}
                          cy={pt.y}
                          r={hoveredBalIdx === pt.i ? 5 : 3}
                          fill="#0f766e"
                          stroke="#ffffff"
                          strokeWidth={1.5}
                          style={{ cursor: "pointer" }}
                          onMouseEnter={() => setHoveredBalIdx(pt.i)}
                          onMouseLeave={() => setHoveredBalIdx(null)}
                        />
                      ))}
                      <text x={85} y={214} fontSize={10} fill="#64748b">
                        {formatDateIt(balanceHistory[0].date)}
                      </text>
                      <text
                        x={735}
                        y={214}
                        textAnchor="end"
                        fontSize={10}
                        fill="#64748b"
                      >
                        {formatDateIt(
                          balanceHistory[balanceHistory.length - 1].date
                        )}
                      </text>
                    </>
                  );
                })()}
              </svg>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
