import { describe, expect, it, vi } from "vitest";
import type { Account, Transaction } from "../types/money";
import {
  computePrintRowsWithBalance,
  computeTotalsByCurrency,
  fetchAllTransactions,
  getActiveCurrencies,
  resolvePrintSourceTransactions,
} from "../utils/ledger";

const ACCOUNTS: Account[] = [
  {
    id: 1,
    name: "Conto EUR",
    account_type: "checking",
    currency: "EUR",
    account_number: "",
    initial_balance_cents: 100000,
    is_archived: false,
    created_at: "2026-01-01T00:00:00Z",
  },
  {
    id: 2,
    name: "Conto USD",
    account_type: "savings",
    currency: "USD",
    account_number: "",
    initial_balance_cents: 50000,
    is_archived: false,
    created_at: "2026-01-01T00:00:00Z",
  },
  {
    id: 3,
    name: "Conto GBP Archiviato",
    account_type: "checking",
    currency: "GBP",
    account_number: "",
    initial_balance_cents: 20000,
    is_archived: true,
    created_at: "2026-01-01T00:00:00Z",
  },
];

const ACCOUNT_MAP = new Map<number, Account>(ACCOUNTS.map((a) => [a.id, a]));

function makeTx(id: number, account_id: number, amount_cents: number, date = "2026-12-01"): Transaction {
  return {
    id,
    account_id,
    category_id: null,
    amount_cents,
    date,
    payee: `Payee ${id}`,
    notes: "",
    status: "verified",
    transfer_peer_id: null,
    created_at: "2026-12-01T00:00:00Z",
  };
}

describe("computeTotalsByCurrency", () => {
  it("segregates totals strictly per currency without blindly summing EUR and USD", () => {
    const txs = [
      makeTx(1, 1, 10000),
      makeTx(2, 1, -2500),
      makeTx(3, 2, 40000),
    ];

    const totals = computeTotalsByCurrency(txs, ACCOUNT_MAP);
    expect(totals).toEqual([
      { currency: "EUR", total_balance_cents: 7500, account_count: 1 },
      { currency: "USD", total_balance_cents: 40000, account_count: 1 },
    ]);
  });

  it("returns empty array when no transactions exist", () => {
    expect(computeTotalsByCurrency([], ACCOUNT_MAP)).toEqual([]);
  });
});

describe("getActiveCurrencies", () => {
  it("returns sorted unique currencies from non-archived accounts only", () => {
    expect(getActiveCurrencies(ACCOUNTS)).toEqual(["EUR", "USD"]);
  });

  it("falls back to EUR when there are no active accounts", () => {
    expect(getActiveCurrencies([ACCOUNTS[2]])).toEqual(["EUR"]);
  });
});

describe("resolvePrintSourceTransactions (MEDIO-8)", () => {
  it("returns empty print array when printLoaded is true even if fallback has rows", () => {
    const fallback = [makeTx(1, 1, 5000)];
    expect(resolvePrintSourceTransactions(true, [], fallback)).toEqual([]);
  });

  it("returns fallback rows only before any print query completes", () => {
    const fallback = [makeTx(1, 1, 5000)];
    expect(resolvePrintSourceTransactions(false, [], fallback)).toEqual(fallback);
  });
});

describe("computePrintRowsWithBalance", () => {
  it("computes chronological running balance per account starting from initial_balance_cents", () => {
    const txs = [
      makeTx(2, 1, -20000, "2026-12-02"),
      makeTx(1, 1, 5000, "2026-12-01"),
      makeTx(3, 2, 10000, "2026-12-01"),
    ];
    const rows = computePrintRowsWithBalance(txs, ACCOUNTS);
    expect(rows.map((r) => ({ id: r.tx.id, bal: r.balance_cents }))).toEqual([
      { id: 1, bal: 105000 },
      { id: 3, bal: 60000 },
      { id: 2, bal: 85000 },
    ]);
  });
});

describe("fetchAllTransactions (MEDIO-8)", () => {
  it("paginates through all pages without truncating silently", async () => {
    const page1 = [makeTx(1, 1, 100), makeTx(2, 1, 200)];
    const page2 = [makeTx(3, 1, 300), makeTx(4, 1, 400)];
    const page3 = [makeTx(5, 1, 500)];

    const fetcher = vi.fn(async ({ offset = 0 }) => {
      if (offset === 0) return page1;
      if (offset === 2) return page2;
      if (offset === 4) return page3;
      return [];
    });

    const result = await fetchAllTransactions(fetcher, { account_id: 1 }, 2);
    expect(result).toHaveLength(5);
    expect(fetcher).toHaveBeenCalledTimes(3);
  });
});
