pub mod commands;
pub use renar_core::{crypto, db, error, io_ops};

use crypto::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::vault_status,
            commands::create_vault,
            commands::unlock_vault,
            commands::lock_vault,
            commands::change_password,
            commands::pick_vault_file,
            commands::pick_backup_file,
            commands::pick_export_file,
            commands::pick_import_file,
            commands::list_accounts,
            commands::create_account,
            commands::update_account,
            commands::archive_account,
            commands::delete_account,
            commands::list_categories,
            commands::create_category,
            commands::update_category,
            commands::delete_category,
            commands::list_transactions,
            commands::create_transaction,
            commands::create_transfer,
            commands::update_transaction,
            commands::delete_transaction,
            commands::set_transaction_status,
            commands::list_recurring_rules,
            commands::create_recurring_rule,
            commands::update_recurring_rule,
            commands::delete_recurring_rule,
            commands::get_upcoming_recurring,
            commands::execute_recurring_rule,
            commands::list_budgets,
            commands::upsert_budget,
            commands::delete_budget,
            commands::get_budget_status,
            commands::get_accounts_summary,
            commands::get_monthly_cashflow,
            commands::get_expenses_by_category,
            commands::get_balance_history,
            commands::create_backup,
            commands::restore_backup,
            commands::export_xlsx,
            commands::export_csv,
            commands::preview_import,
            commands::execute_import,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
