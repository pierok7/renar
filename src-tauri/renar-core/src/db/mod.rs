pub mod accounts;
pub mod budgets;
pub mod recurring;
pub mod reports;
pub mod schema;
pub mod transactions;

use chrono::{Datelike, Days, NaiveDate};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::{MoneyError, MoneyResult};

pub const CURRENT_SCHEMA_VERSION: &str = "3";

// Max lengths for user-provided text fields (BASSO-2)
pub const MAX_NAME_LEN: usize = 200;
pub const MAX_ACCOUNT_NUMBER_LEN: usize = 100;
pub const MAX_PAYEE_LEN: usize = 300;
pub const MAX_NOTES_LEN: usize = 2000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AccountType {
    Checking,
    Savings,
    CreditCard,
    Cash,
    Investment,
}

impl AccountType {
    pub fn as_str(&self) -> &'static str {
        match self {
            AccountType::Checking => "checking",
            AccountType::Savings => "savings",
            AccountType::CreditCard => "credit_card",
            AccountType::Cash => "cash",
            AccountType::Investment => "investment",
        }
    }

    pub fn from_str(s: &str) -> MoneyResult<Self> {
        match s {
            "checking" => Ok(AccountType::Checking),
            "savings" => Ok(AccountType::Savings),
            "credit_card" => Ok(AccountType::CreditCard),
            "cash" => Ok(AccountType::Cash),
            "investment" => Ok(AccountType::Investment),
            _ => Err(MoneyError::Validation(format!(
                "Tipo conto non valido: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CategoryKind {
    Income,
    Expense,
    Transfer,
}

impl CategoryKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            CategoryKind::Income => "income",
            CategoryKind::Expense => "expense",
            CategoryKind::Transfer => "transfer",
        }
    }

    pub fn from_str(s: &str) -> MoneyResult<Self> {
        match s {
            "income" => Ok(CategoryKind::Income),
            "expense" => Ok(CategoryKind::Expense),
            "transfer" => Ok(CategoryKind::Transfer),
            _ => Err(MoneyError::Validation(format!(
                "Tipo categoria non valido: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TransactionStatus {
    Unverified,
    Verified,
    Reconciled,
}

impl TransactionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransactionStatus::Unverified => "unverified",
            TransactionStatus::Verified => "verified",
            TransactionStatus::Reconciled => "reconciled",
        }
    }

    pub fn from_str(s: &str) -> MoneyResult<Self> {
        match s {
            "unverified" => Ok(TransactionStatus::Unverified),
            "verified" => Ok(TransactionStatus::Verified),
            "reconciled" => Ok(TransactionStatus::Reconciled),
            _ => Err(MoneyError::Validation(format!(
                "Stato transazione non valido: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecurringFrequency {
    Weekly,
    Monthly,
    Bimonthly,
    Quarterly,
    Yearly,
}

impl RecurringFrequency {
    pub fn as_str(&self) -> &'static str {
        match self {
            RecurringFrequency::Weekly => "weekly",
            RecurringFrequency::Monthly => "monthly",
            RecurringFrequency::Bimonthly => "bimonthly",
            RecurringFrequency::Quarterly => "quarterly",
            RecurringFrequency::Yearly => "yearly",
        }
    }

    pub fn from_str(s: &str) -> MoneyResult<Self> {
        match s {
            "weekly" => Ok(RecurringFrequency::Weekly),
            "monthly" => Ok(RecurringFrequency::Monthly),
            "bimonthly" => Ok(RecurringFrequency::Bimonthly),
            "quarterly" => Ok(RecurringFrequency::Quarterly),
            "yearly" => Ok(RecurringFrequency::Yearly),
            _ => Err(MoneyError::Validation(format!(
                "Frequenza ricorrenza non valida: {s}"
            ))),
        }
    }

    /// Advances a recurring date using `anchor_day` (1..=31) for monthly/yearly cadences
    /// so end-of-month schedules (29/30/31 and Feb 29 leap years) never drift permanently (`MEDIO-6`).
    pub fn advance_date_with_anchor(&self, date: NaiveDate, anchor_day: u32) -> MoneyResult<NaiveDate> {
        let clamped_anchor = anchor_day.clamp(1, 31);
        match self {
            RecurringFrequency::Weekly => date
                .checked_add_days(Days::new(7))
                .ok_or_else(|| MoneyError::Validation("Overflow calcolo prossima scadenza".to_string())),
            RecurringFrequency::Monthly => add_months_anchored(date, 1, clamped_anchor),
            RecurringFrequency::Bimonthly => add_months_anchored(date, 2, clamped_anchor),
            RecurringFrequency::Quarterly => add_months_anchored(date, 3, clamped_anchor),
            RecurringFrequency::Yearly => add_months_anchored(date, 12, clamped_anchor),
        }
    }

    /// Convenience wrapper deriving `anchor_day` from `date.day()`.
    pub fn advance_date(&self, date: NaiveDate) -> MoneyResult<NaiveDate> {
        self.advance_date_with_anchor(date, date.day())
    }
}

pub fn last_day_of_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(28)
}

fn add_months_anchored(date: NaiveDate, months: u32, anchor_day: u32) -> MoneyResult<NaiveDate> {
    let total_months = (date.month() - 1).checked_add(months).ok_or_else(|| {
        MoneyError::Validation("Overflow calcolo prossima scadenza".to_string())
    })?;
    let year_delta = (total_months / 12) as i32;
    let target_year = date.year().checked_add(year_delta).ok_or_else(|| {
        MoneyError::Validation("Overflow calcolo prossima scadenza".to_string())
    })?;
    let target_month = (total_months % 12) + 1;
    let day = anchor_day.min(last_day_of_month(target_year, target_month));
    NaiveDate::from_ymd_opt(target_year, target_month, day)
        .ok_or_else(|| MoneyError::Validation("Overflow calcolo prossima scadenza".to_string()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: i64,
    pub name: String,
    pub account_type: AccountType,
    pub currency: String,
    #[serde(default)]
    pub account_number: String,
    pub initial_balance_cents: i64,
    pub is_archived: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateAccountInput {
    pub name: String,
    pub account_type: AccountType,
    pub currency: Option<String>,
    #[serde(default)]
    pub account_number: Option<String>,
    pub initial_balance_cents: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateAccountInput {
    pub id: i64,
    pub name: String,
    pub account_type: AccountType,
    pub currency: String,
    #[serde(default)]
    pub account_number: Option<String>,
    pub initial_balance_cents: i64,
    pub is_archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    pub kind: CategoryKind,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCategoryInput {
    pub name: String,
    pub parent_id: Option<i64>,
    pub kind: CategoryKind,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateCategoryInput {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    pub kind: CategoryKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: i64,
    pub account_id: i64,
    pub category_id: Option<i64>,
    pub amount_cents: i64,
    pub date: String,
    pub payee: String,
    pub notes: String,
    pub status: TransactionStatus,
    pub transfer_peer_id: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TransactionFilter {
    pub account_id: Option<i64>,
    pub category_id: Option<i64>,
    pub status: Option<TransactionStatus>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateTransactionInput {
    pub account_id: i64,
    pub category_id: Option<i64>,
    pub amount_cents: i64,
    pub date: String,
    pub payee: String,
    pub notes: Option<String>,
    pub status: Option<TransactionStatus>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateTransferInput {
    pub from_account_id: i64,
    pub to_account_id: i64,
    pub category_id: Option<i64>,
    pub amount_cents: i64,
    pub date: String,
    pub payee: String,
    pub notes: Option<String>,
    pub status: Option<TransactionStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransferResult {
    pub outgoing: Transaction,
    pub incoming: Transaction,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateTransactionInput {
    pub id: i64,
    pub account_id: i64,
    pub category_id: Option<i64>,
    pub amount_cents: i64,
    pub date: String,
    pub payee: String,
    pub notes: String,
    pub status: TransactionStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecurringRule {
    pub id: i64,
    pub account_id: i64,
    pub to_account_id: Option<i64>,
    pub category_id: Option<i64>,
    pub amount_cents: i64,
    pub payee: String,
    pub notes: String,
    pub frequency: RecurringFrequency,
    pub next_due_date: String,
    pub anchor_day: u32,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateRecurringRuleInput {
    pub account_id: i64,
    pub to_account_id: Option<i64>,
    pub category_id: Option<i64>,
    pub amount_cents: i64,
    pub payee: String,
    pub notes: Option<String>,
    pub frequency: RecurringFrequency,
    pub next_due_date: String,
    pub anchor_day: Option<u32>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateRecurringRuleInput {
    pub id: i64,
    pub account_id: i64,
    pub to_account_id: Option<i64>,
    pub category_id: Option<i64>,
    pub amount_cents: i64,
    pub payee: String,
    pub notes: String,
    pub frequency: RecurringFrequency,
    pub next_due_date: String,
    pub anchor_day: Option<u32>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpcomingRecurringItem {
    pub rule: RecurringRule,
    pub is_overdue: bool,
    pub days_until_due: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecuteRecurringResult {
    pub created_transactions: Vec<Transaction>,
    pub updated_rule: RecurringRule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Budget {
    pub id: i64,
    pub category_id: i64,
    pub month: String,
    pub limit_cents: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertBudgetInput {
    pub category_id: i64,
    pub month: String,
    pub limit_cents: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CurrencyTotal {
    pub currency: String,
    pub total_balance_cents: i64,
    pub account_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountSummary {
    pub account: Account,
    pub current_balance_cents: i64,
    pub reconciled_balance_cents: i64,
    pub transaction_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountsSummaryReport {
    pub accounts: Vec<AccountSummary>,
    pub totals_by_currency: Vec<CurrencyTotal>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonthlyCashflowPoint {
    pub month: String,
    pub income_cents: i64,
    pub expense_cents: i64,
    pub net_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategoryExpenseItem {
    pub category_id: Option<i64>,
    pub category_name: String,
    pub total_cents: i64,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BalanceHistoryPoint {
    pub date: String,
    pub balance_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BudgetStatusItem {
    pub budget_id: i64,
    pub category_id: i64,
    pub category_name: String,
    pub month: String,
    pub limit_cents: i64,
    pub spent_cents: i64,
    pub remaining_cents: i64,
    pub percent_used: f64,
}

// ============================================================================
// Validation & Shared Helpers
// ============================================================================

/// Validates strict `YYYY-MM-DD` zero-padded date format (exact length 10, `BASSO-7`).
pub fn validate_date(date_str: &str) -> MoneyResult<NaiveDate> {
    let trimmed = date_str.trim();
    let bytes = trimmed.as_bytes();
    let strict_shape = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !strict_shape {
        return Err(MoneyError::Validation(format!(
            "Data non valida '{date_str}': atteso formato YYYY-MM-DD"
        )));
    }
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").map_err(|_| {
        MoneyError::Validation(format!(
            "Data non valida '{date_str}': atteso formato YYYY-MM-DD"
        ))
    })
}

pub fn validate_budget_month(month: &str) -> MoneyResult<()> {
    if month == "*" {
        return Ok(());
    }
    if month.len() != 7 || month.as_bytes()[4] != b'-' {
        return Err(MoneyError::Validation(format!(
            "Mese budget non valido '{month}': atteso YYYY-MM o *"
        )));
    }
    let probe = format!("{month}-01");
    validate_date(&probe)?;
    Ok(())
}

/// Validates and normalizes an ISO-4217 3-letter currency code (`^[A-Z]{3}$`, `MEDIO-2`).
pub fn validate_currency(raw: &str) -> MoneyResult<String> {
    let upper = raw.trim().to_ascii_uppercase();
    if upper.len() != 3 || !upper.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(MoneyError::Validation(format!(
            "Codice valuta non valido '{raw}': atteso codice ISO-4217 di 3 lettere (es. EUR, USD)"
        )));
    }
    Ok(upper)
}

pub fn validate_max_len(field_label: &str, value: &str, max_chars: usize) -> MoneyResult<()> {
    if value.chars().count() > max_chars {
        return Err(MoneyError::Validation(format!(
            "{field_label} troppo lungo (massimo {max_chars} caratteri)"
        )));
    }
    Ok(())
}

/// Escapes SQL LIKE wildcards (`\`, `%`, `_`) for use with `ESCAPE '\'` (`BASSO-7`).
pub fn escape_like_pattern(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 4);
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Resolves the deterministic default currency for multi-currency reports/budgets (`ALTO-1`):
/// if `currency` is provided and non-empty, validates and normalizes it;
/// otherwise selects the currency of the first active account (`is_archived = 0 ORDER BY id ASC LIMIT 1`),
/// falling back to `"EUR"` if no active accounts exist.
pub fn resolve_report_currency(conn: &Connection, currency: Option<&str>) -> MoneyResult<String> {
    if let Some(raw) = currency.map(str::trim).filter(|s| !s.is_empty()) {
        return validate_currency(raw);
    }
    let first_active: Option<String> = conn
        .query_row(
            "SELECT currency FROM accounts WHERE is_archived = 0 ORDER BY id ASC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    match first_active {
        Some(c) => validate_currency(&c),
        None => Ok("EUR".to_string()),
    }
}

/// Safe checked addition returning `MoneyError::Validation` on `i64` overflow (`BASSO-2`).
pub fn checked_add_cents(a: i64, b: i64, context: &str) -> MoneyResult<i64> {
    a.checked_add(b)
        .ok_or_else(|| MoneyError::Validation(format!("Overflow importo ({context})")))
}

/// Safe checked subtraction returning `MoneyError::Validation` on `i64` overflow (`BASSO-2`).
pub fn checked_sub_cents(a: i64, b: i64, context: &str) -> MoneyResult<i64> {
    a.checked_sub(b)
        .ok_or_else(|| MoneyError::Validation(format!("Overflow importo ({context})")))
}

/// Safe checked negation returning `MoneyError::Validation` on `i64::MIN` (`ALTO-2`).
pub fn checked_neg_cents(a: i64) -> MoneyResult<i64> {
    a.checked_neg()
        .ok_or_else(|| MoneyError::Validation("Importo non valido (overflow)".to_string()))
}

// Re-export all submodule functions so `crate::db::*` remains stable.
pub use accounts::{
    archive_account, create_account, delete_account, get_account, list_accounts, update_account,
};
pub use budgets::{
    create_category, delete_budget, delete_category, get_budget_status, get_category,
    list_budgets, list_categories, update_category, upsert_budget,
};
pub use recurring::{
    create_recurring_rule, delete_recurring_rule, execute_recurring_rule, get_recurring_rule,
    get_upcoming_recurring, list_recurring_rules, update_recurring_rule,
};
pub use reports::{
    get_accounts_summary, get_balance_history, get_expenses_by_category, get_monthly_cashflow,
};
pub use schema::{
    configure_connection, ensure_schema_migrations, init_schema, seed_default_categories,
};
pub use transactions::{
    create_transaction, create_transfer, delete_transaction, get_transaction, list_transactions,
    set_transaction_status, update_transaction,
};

#[cfg(test)]
mod tests;
