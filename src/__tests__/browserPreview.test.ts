import { describe, expect, it } from "vitest";
import type {
  AccountsSummaryReport,
  BudgetStatusItem,
  CategoryExpenseItem,
  MonthlyCashflowPoint,
  RecurringRule,
} from "../types/money";
import { previewInvoke } from "../utils/browserPreview";

describe("browserPreview multi-currency and MEDIO-9 contracts", () => {
  it("returns totals_by_currency sorted by ISO code without net_worth_cents", async () => {
    const report = await previewInvoke<AccountsSummaryReport>("get_accounts_summary");
    expect("net_worth_cents" in report).toBe(false);
    expect(report.totals_by_currency.map((t) => t.currency)).toEqual(["EUR", "USD"]);
    for (const total of report.totals_by_currency) {
      expect(total.account_count).toBeGreaterThan(0);
    }
  });

  it("returns positive expense_cents and consistent net_cents in monthly cashflow (MEDIO-9)", async () => {
    const eur = await previewInvoke<MonthlyCashflowPoint[]>("get_monthly_cashflow", {
      months: 3,
      currency: "EUR",
    });
    expect(eur.length).toBe(3);
    for (const pt of eur) {
      expect(pt.expense_cents).toBeGreaterThanOrEqual(0);
      expect(pt.net_cents).toBe(pt.income_cents - pt.expense_cents);
    }

    const usd = await previewInvoke<MonthlyCashflowPoint[]>("get_monthly_cashflow", {
      months: 3,
      currency: "USD",
    });
    expect(usd.length).toBe(3);
    for (const pt of usd) {
      expect(pt.expense_cents).toBeGreaterThanOrEqual(0);
      expect(pt.net_cents).toBe(pt.income_cents - pt.expense_cents);
    }
  });

  it("returns positive total_cents filtered by currency in expenses by category (MEDIO-9)", async () => {
    const eur = await previewInvoke<CategoryExpenseItem[]>("get_expenses_by_category", {
      startDate: "2026-12-01",
      endDate: "2026-12-31",
      currency: "EUR",
    });
    expect(eur.length).toBe(2);
    for (const item of eur) {
      expect(item.total_cents).toBeGreaterThan(0);
    }

    const usd = await previewInvoke<CategoryExpenseItem[]>("get_expenses_by_category", {
      startDate: "2026-12-01",
      endDate: "2026-12-31",
      currency: "USD",
    });
    expect(usd).toEqual([
      {
        category_id: 4,
        category_name: "Trasporti",
        total_cents: 18500,
        percentage: 100,
      },
    ]);
  });

  it("filters budget status spent_cents strictly by currency", async () => {
    const eur = await previewInvoke<BudgetStatusItem[]>("get_budget_status", {
      month: "2026-12",
      currency: "EUR",
    });
    const usd = await previewInvoke<BudgetStatusItem[]>("get_budget_status", {
      month: "2026-12",
      currency: "USD",
    });
    expect(eur.some((b) => b.spent_cents > 0)).toBe(true);
    expect(usd.every((b) => b.spent_cents === 0)).toBe(true);
  });

  it("includes anchor_day in preview recurring rules", async () => {
    const rules = await previewInvoke<RecurringRule[]>("list_recurring_rules");
    expect(rules.length).toBeGreaterThan(0);
    for (const rule of rules) {
      expect(rule.anchor_day).toBeGreaterThanOrEqual(1);
      expect(rule.anchor_day).toBeLessThanOrEqual(31);
    }
  });
});
