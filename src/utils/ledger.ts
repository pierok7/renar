import type {
  Account,
  CurrencyTotal,
  Transaction,
  TransactionFilter,
} from "../types/money";

export interface PrintRowWithBalance {
  tx: Transaction;
  balance_cents: number;
}

/**
 * Aggregates transactions strictly by ISO-4217 currency.
 * Never sums amounts from accounts with different currencies.
 */
export function computeTotalsByCurrency(
  transactions: Transaction[],
  accountMap: Map<number, Account>
): CurrencyTotal[] {
  const map = new Map<string, { total: number; accountIds: Set<number> }>();
  for (const tx of transactions) {
    const currency = (accountMap.get(tx.account_id)?.currency || "EUR").toUpperCase();
    let entry = map.get(currency);
    if (!entry) {
      entry = { total: 0, accountIds: new Set<number>() };
      map.set(currency, entry);
    }
    entry.total += tx.amount_cents;
    entry.accountIds.add(tx.account_id);
  }
  return Array.from(map.entries())
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([currency, { total, accountIds }]) => ({
      currency,
      total_balance_cents: total,
      account_count: accountIds.size,
    }));
}

/**
 * Returns sorted unique ISO-4217 currencies among active (non-archived) accounts.
 * Falls back to ["EUR"] if there are no active accounts.
 */
export function getActiveCurrencies(accounts: Account[]): string[] {
  const set = new Set<string>();
  for (const acc of accounts) {
    if (!acc.is_archived && acc.currency) {
      set.add(acc.currency.trim().toUpperCase());
    }
  }
  if (set.size === 0) return ["EUR"];
  return Array.from(set).sort((a, b) => a.localeCompare(b));
}

/**
 * Resolves the rows to print without falling back to stale/filtered rows when
 * a print query explicitly returned 0 movements (`MEDIO-8`).
 */
export function resolvePrintSourceTransactions(
  printLoaded: boolean,
  printTransactions: Transaction[],
  fallbackTransactions: Transaction[]
): Transaction[] {
  return printLoaded ? printTransactions : fallbackTransactions;
}

/**
 * Computes chronological running balances per account for print output.
 */
export function computePrintRowsWithBalance(
  source: Transaction[],
  accounts: Account[]
): PrintRowWithBalance[] {
  const sortedAsc = [...source].sort((a, b) =>
    a.date < b.date ? -1 : a.date > b.date ? 1 : a.id - b.id
  );
  const balances = new Map<number, number>();
  for (const a of accounts) {
    balances.set(a.id, a.initial_balance_cents);
  }
  const computed: PrintRowWithBalance[] = [];
  for (const tx of sortedAsc) {
    const next = (balances.get(tx.account_id) ?? 0) + tx.amount_cents;
    balances.set(tx.account_id, next);
    computed.push({ tx, balance_cents: next });
  }
  return computed;
}

/**
 * Fetches all transactions matching a filter across pages without silently
 * truncating at a hardcoded cap (`MEDIO-8`).
 */
export async function fetchAllTransactions(
  fetcher: (filter: TransactionFilter) => Promise<Transaction[]>,
  baseFilter: Omit<TransactionFilter, "limit" | "offset"> = {},
  pageSize = 1000
): Promise<Transaction[]> {
  const all: Transaction[] = [];
  let offset = 0;
  while (true) {
    const batch = await fetcher({
      ...baseFilter,
      limit: pageSize,
      offset,
    });
    all.push(...batch);
    if (batch.length < pageSize) {
      break;
    }
    offset += batch.length;
  }
  return all;
}
