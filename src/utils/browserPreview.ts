import type {
  Account,
  AccountsSummaryReport,
  BalanceHistoryPoint,
  Budget,
  BudgetStatusItem,
  Category,
  CategoryExpenseItem,
  CurrencyTotal,
  MonthlyCashflowPoint,
  RecurringRule,
  Transaction,
  TransactionFilter,
  UpcomingRecurringItem,
  VaultStatus,
} from "../types/money";
import { APP_VERSION } from "./appVersion";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

let previewUnlocked = false;

const PREVIEW_ACCOUNTS: Account[] = [
  {
    id: 1,
    name: "Conto Principale Intesa",
    account_type: "checking",
    currency: "EUR",
    account_number: "IT60 X054 2811 1010 0000 0123 456",
    initial_balance_cents: 450000,
    is_archived: false,
    created_at: "2026-01-01T09:00:00Z",
  },
  {
    id: 2,
    name: "Conto USD Viaggi",
    account_type: "savings",
    currency: "USD",
    account_number: "US89 3704 0044 0532 0130 00",
    initial_balance_cents: 120000,
    is_archived: false,
    created_at: "2026-01-15T09:00:00Z",
  },
  {
    id: 3,
    name: "Contanti",
    account_type: "cash",
    currency: "EUR",
    account_number: "",
    initial_balance_cents: 25000,
    is_archived: false,
    created_at: "2026-02-01T09:00:00Z",
  },
];

const PREVIEW_CATEGORIES: Category[] = [
  { id: 1, name: "Stipendio", parent_id: null, kind: "income" },
  { id: 2, name: "Alimentari", parent_id: null, kind: "expense" },
  { id: 3, name: "Utenze & Casa", parent_id: null, kind: "expense" },
  { id: 4, name: "Trasporti", parent_id: null, kind: "expense" },
  { id: 5, name: "Giroconto", parent_id: null, kind: "transfer" },
];

const previewTransactions: Transaction[] = [
  {
    id: 101,
    account_id: 1,
    category_id: 1,
    amount_cents: 245000,
    date: "2026-12-01",
    payee: "Azienda S.r.l.",
    notes: "Stipendio mensile",
    status: "reconciled",
    transfer_peer_id: null,
    created_at: "2026-12-01T09:00:00Z",
  },
  {
    id: 102,
    account_id: 1,
    category_id: 3,
    amount_cents: -14580,
    date: "2026-12-03",
    payee: "Enel Energia",
    notes: "Bolletta bimestrale",
    status: "verified",
    transfer_peer_id: null,
    created_at: "2026-12-03T10:15:00Z",
  },
  {
    id: 103,
    account_id: 1,
    category_id: 2,
    amount_cents: -8640,
    date: "2026-12-05",
    payee: "Esselunga",
    notes: "Spesa settimanale",
    status: "unverified",
    transfer_peer_id: null,
    created_at: "2026-12-05T18:30:00Z",
  },
  {
    id: 104,
    account_id: 2,
    category_id: 4,
    amount_cents: -18500,
    date: "2026-12-06",
    payee: "Delta Airlines",
    notes: "Prenotazione volo",
    status: "verified",
    transfer_peer_id: null,
    created_at: "2026-12-06T14:20:00Z",
  },
];

const PREVIEW_RECURRING: RecurringRule[] = [
  {
    id: 1,
    account_id: 1,
    to_account_id: null,
    category_id: 3,
    amount_cents: -85000,
    payee: "Affitto Appartamento",
    notes: "Canone mensile",
    frequency: "monthly",
    next_due_date: "2026-12-10",
    anchor_day: 10,
    is_active: true,
  },
];

const PREVIEW_BUDGETS: Budget[] = [
  { id: 1, category_id: 2, month: "2026-12", limit_cents: 45000 },
  { id: 2, category_id: 3, month: "2026-12", limit_cents: 30000 },
];

function resolvePreviewCurrency(currencyArg?: string | null): string {
  if (currencyArg && typeof currencyArg === "string" && currencyArg.trim()) {
    return currencyArg.trim().toUpperCase();
  }
  const activeCurrencies = Array.from(
    new Set(
      PREVIEW_ACCOUNTS.filter((a) => !a.is_archived).map((a) =>
        a.currency.toUpperCase()
      )
    )
  ).sort((a, b) => a.localeCompare(b));
  return activeCurrencies[0] ?? "EUR";
}

function getPreviewAccountIdsForCurrency(currency: string): Set<number> {
  return new Set(
    PREVIEW_ACCOUNTS.filter(
      (a) => !a.is_archived && a.currency.toUpperCase() === currency
    ).map((a) => a.id)
  );
}

export function enableBrowserPreview(): VaultStatus {
  previewUnlocked = true;
  return {
    is_unlocked: true,
    vault_path: "Anteprima Browser (dati dimostrativi).renarvault",
  };
}

export async function previewInvoke<T>(
  cmd: string,
  args?: Record<string, unknown>
): Promise<T> {
  switch (cmd) {
    case "app_info":
      return `Renar ${APP_VERSION} (Anteprima Browser)` as T;
    case "vault_status":
      return {
        is_unlocked: previewUnlocked,
        vault_path: previewUnlocked
          ? "Anteprima Browser (dati dimostrativi).renarvault"
          : null,
      } as T;
    case "lock_vault":
      previewUnlocked = false;
      return { is_unlocked: false, vault_path: null } as T;
    case "list_accounts":
      return [...PREVIEW_ACCOUNTS] as T;
    case "list_categories":
      return [...PREVIEW_CATEGORIES] as T;
    case "list_transactions": {
      const filter = (args?.filter ?? null) as TransactionFilter | null;
      let rows = [...previewTransactions];
      if (filter?.account_id != null) {
        rows = rows.filter((r) => r.account_id === filter.account_id);
      }
      if (filter?.status) {
        rows = rows.filter((r) => r.status === filter.status);
      }
      if (filter?.search) {
        const q = filter.search.toLowerCase();
        rows = rows.filter(
          (r) =>
            r.payee.toLowerCase().includes(q) ||
            r.notes.toLowerCase().includes(q)
        );
      }
      rows.sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : b.id - a.id));
      const offset = filter?.offset ?? 0;
      const limit = filter?.limit;
      if (limit != null) {
        rows = rows.slice(offset, offset + limit);
      } else if (offset > 0) {
        rows = rows.slice(offset);
      }
      return rows as T;
    }
    case "get_accounts_summary": {
      const byCurrency = new Map<string, { total: number; count: number }>();
      const accounts = PREVIEW_ACCOUNTS.map((account) => {
        const txs = previewTransactions.filter((t) => t.account_id === account.id);
        const delta = txs.reduce((s, t) => s + t.amount_cents, 0);
        const recDelta = txs
          .filter((t) => t.status === "reconciled")
          .reduce((s, t) => s + t.amount_cents, 0);
        const current_balance_cents = account.initial_balance_cents + delta;
        if (!account.is_archived) {
          const cur = account.currency.toUpperCase();
          const entry = byCurrency.get(cur) ?? { total: 0, count: 0 };
          entry.total += current_balance_cents;
          entry.count += 1;
          byCurrency.set(cur, entry);
        }
        return {
          account,
          current_balance_cents,
          reconciled_balance_cents: account.initial_balance_cents + recDelta,
          transaction_count: txs.length,
        };
      });
      const totals_by_currency: CurrencyTotal[] = Array.from(byCurrency.entries())
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([currency, { total, count }]) => ({
          currency,
          total_balance_cents: total,
          account_count: count,
        }));
      return { accounts, totals_by_currency } as AccountsSummaryReport as T;
    }
    case "get_monthly_cashflow": {
      const currency = resolvePreviewCurrency(args?.currency as string | null | undefined);
      if (currency === "USD") {
        const points: MonthlyCashflowPoint[] = [
          { month: "2026-10", income_cents: 0, expense_cents: 12000, net_cents: -12000 },
          { month: "2026-11", income_cents: 0, expense_cents: 0, net_cents: 0 },
          { month: "2026-12", income_cents: 0, expense_cents: 18500, net_cents: -18500 },
        ];
        return points as T;
      }
      // MEDIO-9: expense_cents strictly positive, net_cents = income_cents - expense_cents
      const points: MonthlyCashflowPoint[] = [
        { month: "2026-10", income_cents: 245000, expense_cents: 132000, net_cents: 113000 },
        { month: "2026-11", income_cents: 245000, expense_cents: 148500, net_cents: 96500 },
        { month: "2026-12", income_cents: 245000, expense_cents: 23220, net_cents: 221780 },
      ];
      return points as T;
    }
    case "get_expenses_by_category": {
      const currency = resolvePreviewCurrency(args?.currency as string | null | undefined);
      const accountIds = getPreviewAccountIdsForCurrency(currency);
      const catNames = new Map(PREVIEW_CATEGORIES.map((c) => [c.id, c.name]));
      const sums = new Map<number | null, number>();
      let grandTotal = 0;
      for (const tx of previewTransactions) {
        if (!accountIds.has(tx.account_id) || tx.amount_cents >= 0 || tx.transfer_peer_id != null) {
          continue;
        }
        const abs = Math.abs(tx.amount_cents);
        sums.set(tx.category_id, (sums.get(tx.category_id) ?? 0) + abs);
        grandTotal += abs;
      }
      // MEDIO-9: total_cents strictly positive
      const items: CategoryExpenseItem[] = Array.from(sums.entries())
        .map(([category_id, total_cents]) => ({
          category_id,
          category_name:
            (category_id != null ? catNames.get(category_id) : undefined) ??
            "Senza categoria",
          total_cents,
          percentage: grandTotal > 0 ? (total_cents / grandTotal) * 100 : 0,
        }))
        .sort((a, b) => b.total_cents - a.total_cents);
      return items as T;
    }
    case "get_balance_history": {
      const accountId = args?.accountId as number | null | undefined;
      const currency = resolvePreviewCurrency(args?.currency as string | null | undefined);
      const targetAccounts =
        accountId != null
          ? PREVIEW_ACCOUNTS.filter((a) => a.id === accountId)
          : PREVIEW_ACCOUNTS.filter(
              (a) => !a.is_archived && a.currency.toUpperCase() === currency
            );
      const targetIds = new Set(targetAccounts.map((a) => a.id));
      let running = targetAccounts.reduce((s, a) => s + a.initial_balance_cents, 0);
      const daily = new Map<string, number>();
      for (const tx of previewTransactions) {
        if (!targetIds.has(tx.account_id)) continue;
        daily.set(tx.date, (daily.get(tx.date) ?? 0) + tx.amount_cents);
      }
      const pts: BalanceHistoryPoint[] = Array.from(daily.entries())
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([date, delta]) => {
          running += delta;
          return { date, balance_cents: running };
        });
      return pts as T;
    }
    case "list_recurring_rules":
      return [...PREVIEW_RECURRING] as T;
    case "get_upcoming_recurring": {
      const items: UpcomingRecurringItem[] = PREVIEW_RECURRING.map((rule) => ({
        rule,
        is_overdue: false,
        days_until_due: 3,
      }));
      return items as T;
    }
    case "list_budgets":
      return [...PREVIEW_BUDGETS] as T;
    case "get_budget_status": {
      const currency = resolvePreviewCurrency(args?.currency as string | null | undefined);
      const accountIds = getPreviewAccountIdsForCurrency(currency);
      const catNames = new Map(PREVIEW_CATEGORIES.map((c) => [c.id, c.name]));
      const items: BudgetStatusItem[] = PREVIEW_BUDGETS.map((b) => {
        const spent_cents = previewTransactions
          .filter(
            (tx) =>
              accountIds.has(tx.account_id) &&
              tx.category_id === b.category_id &&
              tx.amount_cents < 0 &&
              tx.transfer_peer_id == null
          )
          .reduce((s, tx) => s + Math.abs(tx.amount_cents), 0);
        return {
          budget_id: b.id,
          category_id: b.category_id,
          category_name: catNames.get(b.category_id) ?? "Categoria",
          month: b.month,
          limit_cents: b.limit_cents,
          spent_cents,
          remaining_cents: b.limit_cents - spent_cents,
          percent_used: b.limit_cents > 0 ? (spent_cents / b.limit_cents) * 100 : 0,
        };
      });
      return items as T;
    }
    default:
      throw new Error(
        "Operazione disponibile solo nell'applicazione desktop Renar (non in anteprima browser)."
      );
  }
}
