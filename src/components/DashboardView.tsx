import { useEffect, useState } from "react";
import {
  AlertTriangle,
  CalendarClock,
  Landmark,
  PieChart,
  Play,
  Wallet,
} from "lucide-react";
import {
  AccountsSummaryReport,
  BudgetStatusItem,
  MonthlyCashflowPoint,
  moneyApi,
  UpcomingRecurringItem,
} from "../types/money";
import {
  ACCOUNT_TYPE_LABELS,
  currentMonthIso,
  extractErrorMessage,
  formatCurrency,
  formatDateIt,
} from "../utils/format";

interface DashboardViewProps {
  refreshToken: number;
  onOpenAccountLedger: (accountId: number) => void;
  onNavigateSection: (
    section: "accounts" | "recurring" | "budgets"
  ) => void;
  onDataChanged: (msg?: string) => void;
  onError: (msg: string) => void;
}

export function DashboardView({
  refreshToken,
  onOpenAccountLedger,
  onNavigateSection,
  onDataChanged,
  onError,
}: DashboardViewProps) {
  const [summary, setSummary] = useState<AccountsSummaryReport | null>(null);
  const [selectedCurrency, setSelectedCurrency] = useState<string>("EUR");
  const [cashflow, setCashflow] = useState<MonthlyCashflowPoint[]>([]);
  const [upcoming, setUpcoming] = useState<UpcomingRecurringItem[]>([]);
  const [budgets, setBudgets] = useState<BudgetStatusItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [executingId, setExecutingId] = useState<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      setLoading(true);
      try {
        const [accRep, upc] = await Promise.all([
          moneyApi.getAccountsSummary(),
          moneyApi.getUpcomingRecurring(30),
        ]);
        if (cancelled) return;
        setSummary(accRep);
        setUpcoming(upc);

        const currencies = accRep.totals_by_currency.map((t) => t.currency);
        const activeCurrency = currencies.includes(selectedCurrency)
          ? selectedCurrency
          : currencies[0] ?? "EUR";
        if (activeCurrency !== selectedCurrency) {
          setSelectedCurrency(activeCurrency);
        }

        const month = currentMonthIso();
        const [cf, bdg] = await Promise.all([
          moneyApi.getMonthlyCashflow(2, activeCurrency),
          moneyApi.getBudgetStatus(month, activeCurrency),
        ]);
        if (cancelled) return;
        setCashflow(cf);
        setBudgets(bdg);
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
  }, [refreshToken, selectedCurrency, onError]);

  const handleExecuteRecurring = async (id: number) => {
    setExecutingId(id);
    try {
      const res = await moneyApi.executeRecurringRule(id);
      onDataChanged(
        `Scadenza "${res.updated_rule.payee}" registrata (${res.created_transactions.length} movimenti).`
      );
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setExecutingId(null);
    }
  };

  const currentMonthStr = currentMonthIso();
  const currentCf =
    cashflow.find((p) => p.month === currentMonthStr) ??
    cashflow[cashflow.length - 1] ?? {
      month: currentMonthStr,
      income_cents: 0,
      expense_cents: 0,
      net_cents: 0,
    };

  const activeAccounts =
    summary?.accounts.filter((a) => !a.account.is_archived) ?? [];
  const totalsByCurrency = summary?.totals_by_currency ?? [];
  const availableCurrencies = totalsByCurrency.map((t) => t.currency);

  if (loading && !summary) {
    return <div className="empty-state">Caricamento riepilogo...</div>;
  }

  return (
    <div className="stack-md">
      {availableCurrencies.length > 1 && (
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "flex-end",
            gap: 8,
          }}
        >
          <span className="text-secondary" style={{ fontSize: 12 }}>
            Valuta flussi e budget:
          </span>
          <select
            className="select"
            style={{ width: 110 }}
            value={selectedCurrency}
            onChange={(e) => setSelectedCurrency(e.target.value)}
            aria-label="Valuta flussi e budget"
          >
            {availableCurrencies.map((cur) => (
              <option key={cur} value={cur}>
                {cur}
              </option>
            ))}
          </select>
        </div>
      )}

      <div className="kpi-grid">
        <div className="kpi-card">
          <div className="kpi-label">Patrimonio Netto</div>
          {totalsByCurrency.length <= 1 ? (
            <div
              className={`kpi-value num ${
                (totalsByCurrency[0]?.total_balance_cents ?? 0) >= 0
                  ? "text-income"
                  : "text-expense"
              }`}
            >
              {formatCurrency(
                totalsByCurrency[0]?.total_balance_cents ?? 0,
                totalsByCurrency[0]?.currency ?? "EUR"
              )}
            </div>
          ) : (
            <div className="stack-sm" style={{ gap: 4, marginTop: 4 }}>
              {totalsByCurrency.map((tot) => (
                <div
                  key={tot.currency}
                  className={`num ${
                    tot.total_balance_cents >= 0 ? "text-income" : "text-expense"
                  }`}
                  style={{
                    fontSize: 18,
                    fontWeight: 700,
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "baseline",
                    gap: 8,
                  }}
                >
                  <span>{formatCurrency(tot.total_balance_cents, tot.currency)}</span>
                  <span className="text-muted" style={{ fontSize: 11, fontWeight: 500 }}>
                    {tot.currency} ({tot.account_count})
                  </span>
                </div>
              ))}
            </div>
          )}
          <div className="kpi-sub">
            {activeAccounts.length} conti attivi
          </div>
        </div>

        <div className="kpi-card">
          <div className="kpi-label">Entrate Mese Corrente ({selectedCurrency})</div>
          <div className="kpi-value num text-income">
            {formatCurrency(currentCf.income_cents, selectedCurrency)}
          </div>
          <div className="kpi-sub">Mese {currentMonthStr}</div>
        </div>

        <div className="kpi-card">
          <div className="kpi-label">Uscite Mese Corrente ({selectedCurrency})</div>
          <div className="kpi-value num text-expense">
            {formatCurrency(Math.abs(currentCf.expense_cents), selectedCurrency)}
          </div>
          <div className="kpi-sub">Mese {currentMonthStr}</div>
        </div>

        <div className="kpi-card">
          <div className="kpi-label">Flusso Netto Mese ({selectedCurrency})</div>
          <div
            className={`kpi-value num ${
              currentCf.net_cents >= 0 ? "text-income" : "text-expense"
            }`}
          >
            {formatCurrency(currentCf.net_cents, selectedCurrency)}
          </div>
          <div className="kpi-sub">Entrate − Uscite</div>
        </div>
      </div>

      <div className="dashboard-grid">
        <div className="stack-md">
          <div className="card">
            <div className="card-header">
              <span className="card-title">
                <Landmark size={16} />
                Saldi per Conto
              </span>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => onNavigateSection("accounts")}
              >
                Gestisci Conti
              </button>
            </div>
            <div className="card-body">
              {activeAccounts.length === 0 ? (
                <div className="empty-state">
                  Nessun conto attivo. Crea il primo conto nella sezione Conti.
                </div>
              ) : (
                <div className="accounts-mini-grid">
                  {activeAccounts.map((item) => (
                    <div
                      key={item.account.id}
                      className="account-mini-card"
                      onClick={() => onOpenAccountLedger(item.account.id)}
                      role="button"
                      tabIndex={0}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") onOpenAccountLedger(item.account.id);
                      }}
                    >
                      <div
                        style={{
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                          marginBottom: 4,
                        }}
                      >
                        <strong style={{ fontSize: 13 }}>{item.account.name}</strong>
                        <Wallet size={14} className="text-muted" />
                      </div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)", marginBottom: 8 }}>
                        {ACCOUNT_TYPE_LABELS[item.account.account_type]}
                      </div>
                      <div
                        className={`num ${
                          item.current_balance_cents >= 0
                            ? "text-primary"
                            : "text-expense"
                        }`}
                        style={{ fontSize: 17, fontWeight: 700 }}
                      >
                        {formatCurrency(item.current_balance_cents, item.account.currency)}
                      </div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 3 }}>
                        Riconciliato:{" "}
                        <span className="num">
                          {formatCurrency(item.reconciled_balance_cents, item.account.currency)}
                        </span>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>

          <div className="card">
            <div className="card-header">
              <span className="card-title">
                <PieChart size={16} />
                Principali Budget ({currentMonthStr})
              </span>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => onNavigateSection("budgets")}
              >
                Tutti i Budget
              </button>
            </div>
            <div className="card-body">
              {budgets.length === 0 ? (
                <div className="empty-state">
                  Nessun budget impostato per questo mese.
                </div>
              ) : (
                <div className="stack-sm">
                  {budgets.slice(0, 6).map((b) => {
                    const pct = Math.max(0, b.percent_used);
                    const colorClass =
                      pct > 100
                        ? "progress-red"
                        : pct >= 80
                        ? "progress-yellow"
                        : "progress-green";
                    return (
                      <div key={b.budget_id}>
                        <div
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            fontSize: 12,
                            marginBottom: 4,
                          }}
                        >
                          <strong>{b.category_name}</strong>
                          <span className="num text-secondary">
                            {formatCurrency(b.spent_cents, selectedCurrency)} /{" "}
                            {formatCurrency(b.limit_cents, selectedCurrency)} (
                            {pct.toFixed(0)}%)
                          </span>
                        </div>
                        <div className="progress-track">
                          <div
                            className={`progress-fill ${colorClass}`}
                            style={{ width: `${Math.min(pct, 100)}%` }}
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </div>

        <div className="card" style={{ alignSelf: "start" }}>
          <div className="card-header">
            <span className="card-title">
              <CalendarClock size={16} />
              Prossime Scadenze (30 gg)
            </span>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => onNavigateSection("recurring")}
            >
              Scadenzario
            </button>
          </div>
          <div className="card-body">
            {upcoming.length === 0 ? (
              <div className="empty-state">
                Nessuna scadenza imminente nei prossimi 30 giorni.
              </div>
            ) : (
              <div className="stack-sm">
                {upcoming.map((item) => (
                  <div
                    key={item.rule.id}
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      gap: 10,
                      padding: "10px 12px",
                      borderRadius: "var(--radius-sm)",
                      border: "1px solid var(--border)",
                      background: item.is_overdue
                        ? "var(--expense-soft)"
                        : "var(--bg-subtle)",
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                        <strong style={{ fontSize: 13 }}>{item.rule.payee}</strong>
                        {item.is_overdue ? (
                          <span className="badge badge-overdue">
                            <AlertTriangle size={11} />
                            Scaduta
                          </span>
                        ) : (
                          <span className="badge badge-upcoming">
                            Tra {item.days_until_due} gg
                          </span>
                        )}
                      </div>
                      <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 2 }}>
                        Scadenza: {formatDateIt(item.rule.next_due_date)} •{" "}
                        <span
                          className={`num ${
                            item.rule.amount_cents >= 0
                              ? "text-income"
                              : "text-expense"
                          }`}
                          style={{ fontWeight: 600 }}
                        >
                          {formatCurrency(
                            item.rule.amount_cents,
                            summary?.accounts.find((a) => a.account.id === item.rule.account_id)
                              ?.account.currency ?? "EUR"
                          )}
                        </span>
                      </div>
                    </div>
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      disabled={executingId === item.rule.id}
                      onClick={() => handleExecuteRecurring(item.rule.id)}
                    >
                      <Play size={12} />
                      {executingId === item.rule.id ? "..." : "Registra ora"}
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
