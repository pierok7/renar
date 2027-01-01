pub mod backup;
pub mod csv_ops;
pub mod import_ops;
pub mod pdf_ops;
pub mod spreadsheet_ops;
pub mod xlsx_ops;

use std::collections::HashMap;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db::{self, checked_add_cents};
use crate::error::MoneyResult;

pub const BACKUP_MAGIC: &[u8; 5] = b"MNYB1";
pub(crate) const BACKUP_HEADER_LEN: usize = 5 + 32 + 8; // magic (5) + sha256 (32) + u64 len (8)
pub(crate) const MAX_BACKUP_BYTES: u64 = 256 * 1024 * 1024;

pub const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_IMPORT_ROWS: usize = 100_000;
pub const MAX_IMPORT_COLS: usize = 128;
pub const MAX_PDF_PAGES: usize = 500;

#[derive(Debug, Clone, Serialize)]
pub struct BackupResult {
    pub path: String,
    pub sha256_hex: String,
    pub size_bytes: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportResult {
    pub path: String,
    pub rows_exported: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreview {
    pub format: String,
    pub delimiter: Option<String>,
    pub sheets: Vec<String>,
    pub selected_sheet: Option<String>,
    pub headers: Vec<String>,
    pub sample_rows: Vec<Vec<String>>,
    pub total_rows: usize,
    pub detected_period_start: Option<String>,
    pub detected_period_end: Option<String>,
    pub detected_period_kind: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportColumnMapping {
    pub date_col: usize,
    pub payee_col: usize,
    pub income_col: Option<usize>,
    pub expense_col: Option<usize>,
    pub notes_col: Option<usize>,
    pub category_col: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportRequest {
    pub file_path: String,
    pub account_id: i64,
    pub delimiter: Option<String>,
    pub sheet_name: Option<String>,
    pub has_header: bool,
    pub mapping: ImportColumnMapping,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub excluded_row_indices: Option<Vec<usize>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub imported_count: usize,
    pub skipped_duplicates: usize,
    pub skipped_out_of_period: usize,
    pub skipped_empty: usize,
    pub errors: Vec<String>,
}

pub(crate) const DEFAULT_EXPORT_COLUMNS: [&str; 7] = [
    "date", "account", "payee", "category", "status", "amount", "balance",
];

pub(crate) fn resolve_export_columns(columns: Option<&[String]>) -> Vec<&'static str> {
    let Some(cols) = columns else {
        return DEFAULT_EXPORT_COLUMNS.to_vec();
    };
    let mut resolved: Vec<&'static str> = Vec::new();
    for raw in cols {
        let key = raw.trim().to_ascii_lowercase();
        let canonical = match key.as_str() {
            "date" => Some("date"),
            "account" => Some("account"),
            "payee" => Some("payee"),
            "category" => Some("category"),
            "status" => Some("status"),
            "amount" => Some("amount"),
            "balance" => Some("balance"),
            _ => None,
        };
        if let Some(c) = canonical {
            if !resolved.contains(&c) {
                resolved.push(c);
            }
        }
    }
    if resolved.is_empty() {
        DEFAULT_EXPORT_COLUMNS.to_vec()
    } else {
        resolved
    }
}

pub(crate) fn column_header_it(col: &str) -> &'static str {
    match col {
        "date" => "Data",
        "account" => "Conto",
        "payee" => "Beneficiario",
        "category" => "Categoria",
        "status" => "Stato",
        "amount" => "Importo",
        "balance" => "Rimanenza",
        _ => "",
    }
}

/// Computes running per-account balances in a single unified path (eliminating query duplication, `BASSO-10`)
/// and using checked arithmetic to prevent `i64` overflow (`BASSO-2`).
pub(crate) fn compute_running_balances(
    conn: &Connection,
    accounts: &[db::Account],
    account_id: Option<i64>,
) -> MoneyResult<HashMap<i64, i64>> {
    let mut running: HashMap<i64, i64> = accounts
        .iter()
        .map(|a| (a.id, a.initial_balance_cents))
        .collect();
    let mut balances = HashMap::new();

    let (sql, filter_params): (&str, Vec<rusqlite::types::Value>) = match account_id {
        Some(aid) => (
            "SELECT id, account_id, amount_cents FROM transactions WHERE account_id = ?1 ORDER BY date ASC, id ASC",
            vec![aid.into()],
        ),
        None => (
            "SELECT id, account_id, amount_cents FROM transactions ORDER BY date ASC, id ASC",
            Vec::new(),
        ),
    };

    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(filter_params.iter()), |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
    })?;
    for row in rows {
        let (tx_id, acc_id, amount_cents) = row?;
        let bal = running.entry(acc_id).or_insert(0);
        *bal = checked_add_cents(*bal, amount_cents, "running_balance")?;
        balances.insert(tx_id, *bal);
    }

    Ok(balances)
}

pub(crate) fn format_cents_with_currency(cents: i64, currency: &str) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs_cents = cents.unsigned_abs();
    let cur = if currency.trim().is_empty() {
        "EUR"
    } else {
        currency.trim()
    };
    format!("{sign}{}.{:02} {cur}", abs_cents / 100, abs_cents % 100)
}

/// Neutralizes CSV/XLSX formula injection (DDE) by prefixing dangerous leading characters with `'`.
pub fn sanitize_csv_cell(val: &str) -> String {
    if val.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{val}")
    } else {
        val.to_string()
    }
}

// Re-export submodule functions so `crate::io_ops::*` stays stable.
pub use backup::{create_backup, restore_backup};
pub use csv_ops::{export_csv, parse_amount_to_cents, parse_flexible_date};
pub use import_ops::{execute_import, preview_import};
pub use xlsx_ops::export_xlsx;

#[cfg(test)]
mod tests;
