use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, Months, NaiveDate, Utc};
use rusqlite::{params, Connection};

use crate::error::MoneyResult;

use super::{
    accounts::get_account, checked_add_cents, checked_sub_cents, resolve_report_currency,
    validate_date, Account, AccountSummary, AccountType, AccountsSummaryReport,
    BalanceHistoryPoint, CategoryExpenseItem, CurrencyTotal, MonthlyCashflowPoint,
};

/// Returns per-account summary balances in a single `LEFT JOIN ... GROUP BY` query (`MEDIO-11`)
/// and aggregates active accounts strictly per ISO-4217 currency in `totals_by_currency` (`ALTO-1`).
pub fn get_accounts_summary(conn: &Connection) -> MoneyResult<AccountsSummaryReport> {
    let mut stmt = conn.prepare(
        "SELECT
            a.id,
            a.name,
            a.account_type,
            a.currency,
            a.account_number,
            a.initial_balance_cents,
            a.is_archived,
            a.created_at,
            COALESCE(SUM(t.amount_cents), 0) AS tx_sum,
            COALESCE(SUM(CASE WHEN t.status = 'reconciled' THEN t.amount_cents ELSE 0 END), 0) AS rec_sum,
            COUNT(t.id) AS tx_count
         FROM accounts a
         LEFT JOIN transactions t ON t.account_id = a.id
         GROUP BY a.id
         ORDER BY a.is_archived ASC, a.name ASC",
    )?;

    let rows = stmt.query_map([], |row| {
        let account_type_str: String = row.get(2)?;
        let account_type = AccountType::from_str(&account_type_str).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(
                2,
                rusqlite::types::Type::Text,
                Box::new(e),
            )
        })?;
        let acc = Account {
            id: row.get(0)?,
            name: row.get(1)?,
            account_type,
            currency: row.get(3)?,
            account_number: row.get(4)?,
            initial_balance_cents: row.get(5)?,
            is_archived: row.get::<_, i64>(6)? != 0,
            created_at: row.get(7)?,
        };
        let tx_sum: i64 = row.get(8)?;
        let rec_sum: i64 = row.get(9)?;
        let tx_count: i64 = row.get(10)?;
        Ok((acc, tx_sum, rec_sum, tx_count))
    })?;

    let mut summaries = Vec::new();
    let mut by_currency: BTreeMap<String, (i64, i64)> = BTreeMap::new();

    for row in rows {
        let (acc, tx_sum, rec_sum, tx_count) = row?;
        let current_balance_cents =
            checked_add_cents(acc.initial_balance_cents, tx_sum, "current_balance_cents")?;
        let reconciled_balance_cents =
            checked_add_cents(acc.initial_balance_cents, rec_sum, "reconciled_balance_cents")?;

        if !acc.is_archived {
            let entry = by_currency
                .entry(acc.currency.to_ascii_uppercase())
                .or_insert((0, 0));
            entry.0 = checked_add_cents(entry.0, current_balance_cents, "totals_by_currency")?;
            entry.1 = entry.1.saturating_add(1);
        }

        summaries.push(AccountSummary {
            account: acc,
            current_balance_cents,
            reconciled_balance_cents,
            transaction_count: tx_count,
        });
    }

    let totals_by_currency = by_currency
        .into_iter()
        .map(|(currency, (total_balance_cents, account_count))| CurrencyTotal {
            currency,
            total_balance_cents,
            account_count,
        })
        .collect();

    Ok(AccountsSummaryReport {
        accounts: summaries,
        totals_by_currency,
    })
}

/// Computes monthly cashflow strictly filtered by ISO-4217 currency (`ALTO-1`).
pub fn get_monthly_cashflow(
    conn: &Connection,
    months: Option<i64>,
    currency: Option<String>,
) -> MoneyResult<Vec<MonthlyCashflowPoint>> {
    let target_currency = resolve_report_currency(conn, currency.as_deref())?;
    let count = months.unwrap_or(12).clamp(1, 120) as u32;
    let today = Utc::now().date_naive();
    let current_month_start =
        NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);

    let mut month_keys = Vec::with_capacity(count as usize);
    for i in (0..count).rev() {
        if let Some(d) = current_month_start.checked_sub_months(Months::new(i)) {
            month_keys.push(d.format("%Y-%m").to_string());
        }
    }

    let first_month = month_keys
        .first()
        .cloned()
        .unwrap_or_else(|| current_month_start.format("%Y-%m").to_string());
    let start_date = format!("{first_month}-01");

    let mut stmt = conn.prepare(
        "SELECT
            SUBSTR(t.date, 1, 7) AS ym,
            COALESCE(SUM(CASE WHEN t.amount_cents > 0 THEN t.amount_cents ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN t.amount_cents < 0 THEN ABS(t.amount_cents) ELSE 0 END), 0)
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id
         WHERE t.date >= ?1
           AND t.transfer_peer_id IS NULL
           AND a.currency = ?2
         GROUP BY ym",
    )?;

    let mut map: HashMap<String, (i64, i64)> = HashMap::new();
    let rows = stmt.query_map(params![start_date, target_currency], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    for r in rows {
        let (ym, inc, exp) = r?;
        map.insert(ym, (inc, exp));
    }

    let mut points = Vec::with_capacity(month_keys.len());
    for m in month_keys {
        let (income_cents, expense_cents) = *map.get(&m).unwrap_or(&(0, 0));
        let net_cents = checked_sub_cents(income_cents, expense_cents, "net_cents")?;
        points.push(MonthlyCashflowPoint {
            month: m,
            income_cents,
            expense_cents,
            net_cents,
        });
    }

    Ok(points)
}

/// Computes expense totals by category strictly filtered by ISO-4217 currency (`ALTO-1`).
pub fn get_expenses_by_category(
    conn: &Connection,
    start_date: &str,
    end_date: &str,
    currency: Option<String>,
) -> MoneyResult<Vec<CategoryExpenseItem>> {
    validate_date(start_date)?;
    validate_date(end_date)?;
    let target_currency = resolve_report_currency(conn, currency.as_deref())?;

    let mut stmt = conn.prepare(
        "SELECT t.category_id, COALESCE(c.name, 'Senza categoria'), COALESCE(SUM(ABS(t.amount_cents)), 0)
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.date >= ?1
           AND t.date <= ?2
           AND t.amount_cents < 0
           AND t.transfer_peer_id IS NULL
           AND a.currency = ?3
         GROUP BY t.category_id, c.name
         ORDER BY SUM(ABS(t.amount_cents)) DESC",
    )?;

    let rows = stmt.query_map(params![start_date, end_date, target_currency], |r| {
        Ok((
            r.get::<_, Option<i64>>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;

    let mut raw_items = Vec::new();
    let mut grand_total: i64 = 0;
    for r in rows {
        let (cid, cname, total) = r?;
        grand_total = checked_add_cents(grand_total, total, "category_grand_total")?;
        raw_items.push((cid, cname, total));
    }

    let items = raw_items
        .into_iter()
        .map(|(category_id, category_name, total_cents)| {
            let percentage = if grand_total > 0 {
                (total_cents as f64 / grand_total as f64) * 100.0
            } else {
                0.0
            };
            CategoryExpenseItem {
                category_id,
                category_name,
                total_cents,
                percentage,
            }
        })
        .collect();

    Ok(items)
}

/// Computes balance history for a single account (using that account's currency) or across
/// active accounts strictly filtered by ISO-4217 currency (`ALTO-1`).
pub fn get_balance_history(
    conn: &Connection,
    account_id: Option<i64>,
    start_date: &str,
    end_date: &str,
    currency: Option<String>,
) -> MoneyResult<Vec<BalanceHistoryPoint>> {
    validate_date(start_date)?;
    validate_date(end_date)?;

    let (base_initial, prior_sum, daily_deltas): (i64, i64, BTreeMap<String, i64>) =
        if let Some(id) = account_id {
            let acc = get_account(conn, id)?;
            let prior: i64 = conn.query_row(
                "SELECT COALESCE(SUM(amount_cents), 0) FROM transactions WHERE account_id = ?1 AND date < ?2",
                params![id, start_date],
                |r| r.get(0),
            )?;
            let mut deltas = BTreeMap::new();
            let mut stmt = conn.prepare(
                "SELECT date, COALESCE(SUM(amount_cents), 0)
                 FROM transactions
                 WHERE account_id = ?1 AND date >= ?2 AND date <= ?3
                 GROUP BY date
                 ORDER BY date ASC",
            )?;
            let rows = stmt.query_map(params![id, start_date, end_date], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?;
            for r in rows {
                let (d, delta) = r?;
                deltas.insert(d, delta);
            }
            (acc.initial_balance_cents, prior, deltas)
        } else {
            let target_currency = resolve_report_currency(conn, currency.as_deref())?;
            let base: i64 = conn.query_row(
                "SELECT COALESCE(SUM(initial_balance_cents), 0)
                 FROM accounts
                 WHERE is_archived = 0 AND currency = ?1",
                params![target_currency],
                |r| r.get(0),
            )?;
            let prior: i64 = conn.query_row(
                "SELECT COALESCE(SUM(t.amount_cents), 0)
                 FROM transactions t
                 JOIN accounts a ON a.id = t.account_id
                 WHERE a.is_archived = 0 AND a.currency = ?1 AND t.date < ?2",
                params![target_currency, start_date],
                |r| r.get(0),
            )?;
            let mut deltas = BTreeMap::new();
            let mut stmt = conn.prepare(
                "SELECT t.date, COALESCE(SUM(t.amount_cents), 0)
                 FROM transactions t
                 JOIN accounts a ON a.id = t.account_id
                 WHERE a.is_archived = 0 AND a.currency = ?1 AND t.date >= ?2 AND t.date <= ?3
                 GROUP BY t.date
                 ORDER BY t.date ASC",
            )?;
            let rows = stmt.query_map(params![target_currency, start_date, end_date], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?;
            for r in rows {
                let (d, delta) = r?;
                deltas.insert(d, delta);
            }
            (base, prior, deltas)
        };

    let mut running = checked_add_cents(base_initial, prior_sum, "balance_history_start")?;
    let mut points = Vec::new();
    if !daily_deltas.contains_key(start_date) {
        points.push(BalanceHistoryPoint {
            date: start_date.to_string(),
            balance_cents: running,
        });
    }
    for (date, delta) in daily_deltas {
        running = checked_add_cents(running, delta, "balance_history_step")?;
        points.push(BalanceHistoryPoint {
            date,
            balance_cents: running,
        });
    }

    Ok(points)
}
