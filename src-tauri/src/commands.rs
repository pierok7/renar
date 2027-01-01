use std::path::PathBuf;
use tauri::State;
use zeroize::Zeroizing;

use crate::crypto::{self, AppState, VaultStatus};
use crate::db::{
    self, Account, AccountsSummaryReport, BalanceHistoryPoint, Budget, BudgetStatusItem, Category,
    CategoryExpenseItem, CreateAccountInput, CreateCategoryInput, CreateRecurringRuleInput,
    CreateTransactionInput, CreateTransferInput, ExecuteRecurringResult, MonthlyCashflowPoint,
    RecurringRule, Transaction, TransactionFilter, TransactionStatus, TransferResult,
    UpcomingRecurringItem, UpdateAccountInput, UpdateCategoryInput, UpdateRecurringRuleInput,
    UpdateTransactionInput, UpsertBudgetInput,
};
use crate::error::{MoneyError, MoneyResult};
use crate::io_ops::{self, BackupResult, ExportResult, ImportPreview, ImportRequest, ImportResult};

// ============================================================================
// App & Vault Commands
// ============================================================================

#[tauri::command]
pub fn app_info() -> &'static str {
    concat!("Renar v", env!("CARGO_PKG_VERSION"), " (offline_local)")
}

#[tauri::command]
pub fn vault_status(state: State<'_, AppState>) -> MoneyResult<VaultStatus> {
    crypto::vault_status(&state)
}

#[tauri::command]
pub async fn create_vault(
    state: State<'_, AppState>,
    path: String,
    password: String,
) -> MoneyResult<VaultStatus> {
    let app_state = state.inner().clone();
    let password = Zeroizing::new(password);
    tauri::async_runtime::spawn_blocking(move || {
        crypto::create_vault(&app_state, &PathBuf::from(path), &password)
    })
    .await
    .map_err(|e| MoneyError::Io(format!("Task create_vault fallito: {e}")))?
}

#[tauri::command]
pub async fn unlock_vault(
    state: State<'_, AppState>,
    path: String,
    password: String,
) -> MoneyResult<VaultStatus> {
    let app_state = state.inner().clone();
    let password = Zeroizing::new(password);
    tauri::async_runtime::spawn_blocking(move || {
        crypto::unlock_vault(&app_state, &PathBuf::from(path), &password)
    })
    .await
    .map_err(|e| MoneyError::Io(format!("Task unlock_vault fallito: {e}")))?
}

#[tauri::command]
pub fn lock_vault(state: State<'_, AppState>) -> MoneyResult<VaultStatus> {
    crypto::lock_vault(&state)
}

#[tauri::command]
pub async fn change_password(
    state: State<'_, AppState>,
    current_password: String,
    new_password: String,
) -> MoneyResult<()> {
    let app_state = state.inner().clone();
    let current_password = Zeroizing::new(current_password);
    let new_password = Zeroizing::new(new_password);
    tauri::async_runtime::spawn_blocking(move || {
        crypto::change_password(&app_state, &current_password, &new_password)
    })
    .await
    .map_err(|e| MoneyError::Io(format!("Task change_password fallito: {e}")))?
}

// ============================================================================
// File Dialog Commands (rfd) — MUST stay on UI thread for macOS compatibility
// ============================================================================

#[tauri::command]
pub fn pick_vault_file(mode: String) -> Option<String> {
    let picked = match mode.as_str() {
        "create" => rfd::FileDialog::new()
            .add_filter("Renar Vault", &["renarvault"])
            .set_file_name("mio_patrimonio.renarvault")
            .save_file(),
        _ => rfd::FileDialog::new()
            .add_filter("Renar / Money Vault", &["renarvault", "moneyvault"])
            .pick_file(),
    };
    picked.map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
pub fn pick_backup_file(state: State<'_, AppState>, mode: String) -> MoneyResult<Option<String>> {
    if mode == "save" {
        state.ensure_unlocked()?;
    }
    let picked = match mode.as_str() {
        "save" => rfd::FileDialog::new()
            .add_filter("Renar Backup", &["renarbak"])
            .set_file_name("renar_backup.renarbak")
            .save_file(),
        _ => rfd::FileDialog::new()
            .add_filter("Renar / Money Backup", &["renarbak", "moneybak"])
            .pick_file(),
    };
    Ok(picked.map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn pick_export_file(state: State<'_, AppState>, format: String) -> MoneyResult<Option<String>> {
    state.ensure_unlocked()?;
    let dialog = match format.as_str() {
        "csv" => rfd::FileDialog::new()
            .add_filter("CSV", &["csv"])
            .set_file_name("movimenti.csv"),
        _ => rfd::FileDialog::new()
            .add_filter("Excel Workbook", &["xlsx"])
            .set_file_name("renar_export.xlsx"),
    };
    Ok(dialog.save_file().map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn pick_import_file(state: State<'_, AppState>) -> MoneyResult<Option<String>> {
    state.ensure_unlocked()?;
    Ok(rfd::FileDialog::new()
        .add_filter(
            "Estratti conto (CSV, Excel, PDF)",
            &["csv", "txt", "xls", "xlsx", "pdf"],
        )
        .add_filter("CSV", &["csv", "txt"])
        .add_filter("Excel", &["xls", "xlsx"])
        .add_filter("PDF", &["pdf"])
        .pick_file()
        .map(|p| p.to_string_lossy().to_string()))
}

// ============================================================================
// Accounts Commands
// ============================================================================

#[tauri::command]
pub fn list_accounts(
    state: State<'_, AppState>,
    include_archived: Option<bool>,
) -> MoneyResult<Vec<Account>> {
    state.with_session_read(|conn| db::list_accounts(conn, include_archived.unwrap_or(false)))
}

#[tauri::command]
pub fn create_account(
    state: State<'_, AppState>,
    input: CreateAccountInput,
) -> MoneyResult<Account> {
    state.with_session_write(|conn| db::create_account(conn, input))
}

#[tauri::command]
pub fn update_account(
    state: State<'_, AppState>,
    input: UpdateAccountInput,
) -> MoneyResult<Account> {
    state.with_session_write(|conn| db::update_account(conn, input))
}

#[tauri::command]
pub fn archive_account(
    state: State<'_, AppState>,
    id: i64,
    archived: bool,
) -> MoneyResult<Account> {
    state.with_session_write(|conn| db::archive_account(conn, id, archived))
}

#[tauri::command]
pub fn delete_account(state: State<'_, AppState>, id: i64) -> MoneyResult<()> {
    state.with_session_write(|conn| db::delete_account(conn, id))
}

// ============================================================================
// Categories Commands
// ============================================================================

#[tauri::command]
pub fn list_categories(state: State<'_, AppState>) -> MoneyResult<Vec<Category>> {
    state.with_session_read(db::list_categories)
}

#[tauri::command]
pub fn create_category(
    state: State<'_, AppState>,
    input: CreateCategoryInput,
) -> MoneyResult<Category> {
    state.with_session_write(|conn| db::create_category(conn, input))
}

#[tauri::command]
pub fn update_category(
    state: State<'_, AppState>,
    input: UpdateCategoryInput,
) -> MoneyResult<Category> {
    state.with_session_write(|conn| db::update_category(conn, input))
}

#[tauri::command]
pub fn delete_category(state: State<'_, AppState>, id: i64) -> MoneyResult<()> {
    state.with_session_write(|conn| db::delete_category(conn, id))
}

// ============================================================================
// Transactions & Transfers Commands
// ============================================================================

#[tauri::command]
pub fn list_transactions(
    state: State<'_, AppState>,
    filter: Option<TransactionFilter>,
) -> MoneyResult<Vec<Transaction>> {
    let f = filter.unwrap_or(TransactionFilter {
        account_id: None,
        category_id: None,
        status: None,
        start_date: None,
        end_date: None,
        search: None,
        limit: None,
        offset: None,
    });
    state.with_session_read(|conn| db::list_transactions(conn, f))
}

#[tauri::command]
pub fn create_transaction(
    state: State<'_, AppState>,
    input: CreateTransactionInput,
) -> MoneyResult<Transaction> {
    state.with_session_write(|conn| db::create_transaction(conn, input))
}

#[tauri::command]
pub fn create_transfer(
    state: State<'_, AppState>,
    input: CreateTransferInput,
) -> MoneyResult<TransferResult> {
    state.with_session_write(|conn| db::create_transfer(conn, input))
}

#[tauri::command]
pub fn update_transaction(
    state: State<'_, AppState>,
    input: UpdateTransactionInput,
) -> MoneyResult<Transaction> {
    state.with_session_write(|conn| db::update_transaction(conn, input))
}

#[tauri::command]
pub fn delete_transaction(state: State<'_, AppState>, id: i64) -> MoneyResult<()> {
    state.with_session_write(|conn| db::delete_transaction(conn, id))
}

#[tauri::command]
pub fn set_transaction_status(
    state: State<'_, AppState>,
    id: i64,
    status: TransactionStatus,
) -> MoneyResult<Transaction> {
    state.with_session_write(|conn| db::set_transaction_status(conn, id, status))
}

// ============================================================================
// Recurring Rules Commands
// ============================================================================

#[tauri::command]
pub fn list_recurring_rules(state: State<'_, AppState>) -> MoneyResult<Vec<RecurringRule>> {
    state.with_session_read(db::list_recurring_rules)
}

#[tauri::command]
pub fn create_recurring_rule(
    state: State<'_, AppState>,
    input: CreateRecurringRuleInput,
) -> MoneyResult<RecurringRule> {
    state.with_session_write(|conn| db::create_recurring_rule(conn, input))
}

#[tauri::command]
pub fn update_recurring_rule(
    state: State<'_, AppState>,
    input: UpdateRecurringRuleInput,
) -> MoneyResult<RecurringRule> {
    state.with_session_write(|conn| db::update_recurring_rule(conn, input))
}

#[tauri::command]
pub fn delete_recurring_rule(state: State<'_, AppState>, id: i64) -> MoneyResult<()> {
    state.with_session_write(|conn| db::delete_recurring_rule(conn, id))
}

#[tauri::command]
pub fn get_upcoming_recurring(
    state: State<'_, AppState>,
    days_ahead: Option<i64>,
) -> MoneyResult<Vec<UpcomingRecurringItem>> {
    state.with_session_read(|conn| {
        db::get_upcoming_recurring(conn, days_ahead.unwrap_or(30), None)
    })
}

#[tauri::command]
pub fn execute_recurring_rule(
    state: State<'_, AppState>,
    id: i64,
    override_date: Option<String>,
) -> MoneyResult<ExecuteRecurringResult> {
    state.with_session_write(|conn| db::execute_recurring_rule(conn, id, override_date))
}

// ============================================================================
// Budgets Commands
// ============================================================================

#[tauri::command]
pub fn list_budgets(state: State<'_, AppState>) -> MoneyResult<Vec<Budget>> {
    state.with_session_read(db::list_budgets)
}

#[tauri::command]
pub fn upsert_budget(
    state: State<'_, AppState>,
    input: UpsertBudgetInput,
) -> MoneyResult<Budget> {
    state.with_session_write(|conn| db::upsert_budget(conn, input))
}

#[tauri::command]
pub fn delete_budget(state: State<'_, AppState>, id: i64) -> MoneyResult<()> {
    state.with_session_write(|conn| db::delete_budget(conn, id))
}

#[tauri::command]
pub fn get_budget_status(
    state: State<'_, AppState>,
    month: String,
    currency: Option<String>,
) -> MoneyResult<Vec<BudgetStatusItem>> {
    state.with_session_read(|conn| db::get_budget_status(conn, &month, currency))
}

// ============================================================================
// Reports Commands
// ============================================================================

#[tauri::command]
pub fn get_accounts_summary(state: State<'_, AppState>) -> MoneyResult<AccountsSummaryReport> {
    state.with_session_read(db::get_accounts_summary)
}

#[tauri::command]
pub fn get_monthly_cashflow(
    state: State<'_, AppState>,
    months: Option<i64>,
    currency: Option<String>,
) -> MoneyResult<Vec<MonthlyCashflowPoint>> {
    state.with_session_read(|conn| db::get_monthly_cashflow(conn, months, currency))
}

#[tauri::command]
pub fn get_expenses_by_category(
    state: State<'_, AppState>,
    start_date: String,
    end_date: String,
    currency: Option<String>,
) -> MoneyResult<Vec<CategoryExpenseItem>> {
    state.with_session_read(|conn| {
        db::get_expenses_by_category(conn, &start_date, &end_date, currency)
    })
}

#[tauri::command]
pub fn get_balance_history(
    state: State<'_, AppState>,
    account_id: Option<i64>,
    start_date: String,
    end_date: String,
    currency: Option<String>,
) -> MoneyResult<Vec<BalanceHistoryPoint>> {
    state.with_session_read(|conn| {
        db::get_balance_history(conn, account_id, &start_date, &end_date, currency)
    })
}

// ============================================================================
// Backup, Restore, Export & Import Commands (async + spawn_blocking per MEDIO-11)
// ============================================================================

#[tauri::command]
pub async fn create_backup(
    state: State<'_, AppState>,
    backup_path: String,
) -> MoneyResult<BackupResult> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        io_ops::create_backup(&app_state, &PathBuf::from(backup_path))
    })
    .await
    .map_err(|e| MoneyError::Io(format!("Task create_backup fallito: {e}")))?
}

#[tauri::command]
pub async fn restore_backup(
    state: State<'_, AppState>,
    backup_path: String,
    backup_password: String,
    target_vault_path: Option<String>,
) -> MoneyResult<VaultStatus> {
    let app_state = state.inner().clone();
    let backup_password = Zeroizing::new(backup_password);
    tauri::async_runtime::spawn_blocking(move || {
        let target = target_vault_path.map(PathBuf::from);
        io_ops::restore_backup(
            &app_state,
            &PathBuf::from(backup_path),
            &backup_password,
            target.as_deref(),
        )
    })
    .await
    .map_err(|e| MoneyError::Io(format!("Task restore_backup fallito: {e}")))?
}

#[tauri::command]
pub async fn export_xlsx(
    state: State<'_, AppState>,
    output_path: String,
    account_id: Option<i64>,
    columns: Option<Vec<String>>,
) -> MoneyResult<ExportResult> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_state.with_session_read(|conn| {
            io_ops::export_xlsx(conn, &PathBuf::from(output_path), account_id, columns)
        })
    })
    .await
    .map_err(|e| MoneyError::Io(format!("Task export_xlsx fallito: {e}")))?
}

#[tauri::command]
pub async fn export_csv(
    state: State<'_, AppState>,
    output_path: String,
    filter: Option<TransactionFilter>,
    account_id: Option<i64>,
    columns: Option<Vec<String>>,
) -> MoneyResult<ExportResult> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_state.with_session_read(|conn| {
            io_ops::export_csv(conn, &PathBuf::from(output_path), filter, account_id, columns)
        })
    })
    .await
    .map_err(|e| MoneyError::Io(format!("Task export_csv fallito: {e}")))?
}

/// Requires an unlocked vault (`BASSO-1`).
#[tauri::command]
pub async fn preview_import(
    state: State<'_, AppState>,
    file_path: String,
    sheet_name: Option<String>,
    delimiter: Option<String>,
) -> MoneyResult<ImportPreview> {
    let app_state = state.inner().clone();
    app_state.ensure_unlocked()?;
    tauri::async_runtime::spawn_blocking(move || {
        app_state.ensure_unlocked()?;
        io_ops::preview_import(
            &PathBuf::from(file_path),
            sheet_name.as_deref(),
            delimiter.as_deref(),
        )
    })
    .await
    .map_err(|e| MoneyError::Io(format!("Task preview_import fallito: {e}")))?
}

#[tauri::command]
pub async fn execute_import(
    state: State<'_, AppState>,
    request: ImportRequest,
) -> MoneyResult<ImportResult> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_state.with_session_write(|conn| io_ops::execute_import(conn, request))
    })
    .await
    .map_err(|e| MoneyError::Io(format!("Task execute_import fallito: {e}")))?
}
