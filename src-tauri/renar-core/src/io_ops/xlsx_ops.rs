use std::collections::HashMap;
use std::path::Path;

use rusqlite::Connection;
use rust_xlsxwriter::{Format, Workbook};

use crate::crypto;
use crate::db::{self, validate_currency, TransactionFilter};
use crate::error::{MoneyError, MoneyResult};

use super::{
    column_header_it, compute_running_balances, resolve_export_columns, sanitize_csv_cell,
    ExportResult,
};

fn xlsx_currency_format(currency: &str) -> MoneyResult<Format> {
    // MEDIO-2: validate strict ISO-4217 code before embedding in XML format string
    let validated = validate_currency(currency)?;
    let num_fmt = match validated.as_str() {
        "EUR" => "#,##0.00 \"€\"".to_string(),
        "USD" => "\"$\"#,##0.00".to_string(),
        "GBP" => "\"£\"#,##0.00".to_string(),
        "CHF" => "\"CHF \"#,##0.00".to_string(),
        other => format!("#,##0.00 \"{other}\""),
    };
    Ok(Format::new().set_num_format(&num_fmt))
}

/// Exports accounts, movements, and category summary to an Excel `.xlsx` workbook.
/// - Applies `sanitize_csv_cell` to every user-derived string cell (`MEDIO-2`).
/// - Validates currency codes strictly as ISO-4217 (`MEDIO-2`).
/// - Serializes in RAM (`save_to_buffer`) and persists via `atomic_write_bytes` with `0o600` (`MEDIO-1`).
pub fn export_xlsx(
    conn: &Connection,
    output_path: &Path,
    account_id: Option<i64>,
    columns: Option<Vec<String>>,
) -> MoneyResult<ExportResult> {
    let summary = db::get_accounts_summary(conn)?;
    let categories = db::list_categories(conn)?;
    let cat_map: HashMap<i64, String> = categories.iter().map(|c| (c.id, c.name.clone())).collect();
    let all_accounts: Vec<db::Account> = summary.accounts.iter().map(|a| a.account.clone()).collect();
    let acc_map: HashMap<i64, &db::Account> =
        all_accounts.iter().map(|a| (a.id, a)).collect();

    let filtered_accounts: Vec<&db::AccountSummary> = summary
        .accounts
        .iter()
        .filter(|a| account_id.map_or(true, |aid| a.account.id == aid))
        .collect();

    let transactions = db::list_transactions(
        conn,
        TransactionFilter {
            account_id,
            category_id: None,
            status: None,
            start_date: None,
            end_date: None,
            search: None,
            limit: None,
            offset: None,
        },
    )?;

    let selected_cols = resolve_export_columns(columns.as_deref());
    let balances = compute_running_balances(conn, &all_accounts, account_id)?;

    let mut workbook = Workbook::new();
    let header_fmt = Format::new().set_bold();
    let money_fmt = Format::new().set_num_format("#,##0.00");
    let mut cur_formats: HashMap<String, Format> = HashMap::new();
    for acc in &all_accounts {
        let cur_key = validate_currency(&acc.currency)?;
        if !cur_formats.contains_key(&cur_key) {
            cur_formats.insert(cur_key.clone(), xlsx_currency_format(&cur_key)?);
        }
    }

    // Sheet 1: Conti
    {
        let ws = workbook.add_worksheet();
        ws.set_name("Conti")
            .map_err(|e| MoneyError::Io(e.to_string()))?;
        let headers = [
            "ID",
            "Nome",
            "Tipo",
            "Valuta",
            "Numero Conto",
            "Saldo Iniziale",
            "Saldo Attuale",
            "Saldo Riconciliato",
            "Archiviato",
        ];
        for (col, h) in headers.iter().enumerate() {
            ws.write_string_with_format(0, col as u16, *h, &header_fmt)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
        }
        for (idx, item) in filtered_accounts.iter().enumerate() {
            let row = (idx + 1) as u32;
            let fmt = cur_formats
                .get(&item.account.currency.to_ascii_uppercase())
                .unwrap_or(&money_fmt);
            ws.write_number(row, 0, item.account.id as f64)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_string(row, 1, sanitize_csv_cell(&item.account.name))
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_string(row, 2, item.account.account_type.as_str())
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_string(row, 3, sanitize_csv_cell(&item.account.currency))
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_string(row, 4, sanitize_csv_cell(&item.account.account_number))
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_number_with_format(
                row,
                5,
                item.account.initial_balance_cents as f64 / 100.0,
                fmt,
            )
            .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_number_with_format(
                row,
                6,
                item.current_balance_cents as f64 / 100.0,
                fmt,
            )
            .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_number_with_format(
                row,
                7,
                item.reconciled_balance_cents as f64 / 100.0,
                fmt,
            )
            .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_string(row, 8, if item.account.is_archived { "Sì" } else { "No" })
                .map_err(|e| MoneyError::Io(e.to_string()))?;
        }
    }

    // Sheet 2: Movimenti
    {
        let ws = workbook.add_worksheet();
        ws.set_name("Movimenti")
            .map_err(|e| MoneyError::Io(e.to_string()))?;
        for (col_idx, col_key) in selected_cols.iter().enumerate() {
            ws.write_string_with_format(0, col_idx as u16, column_header_it(col_key), &header_fmt)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
        }
        for (idx, tx) in transactions.iter().enumerate() {
            let row = (idx + 1) as u32;
            let acc_opt = acc_map.get(&tx.account_id).copied();
            let acc_name = acc_opt.map(|a| a.name.as_str()).unwrap_or("Sconosciuto");
            let acc_cur = acc_opt.map(|a| a.currency.as_str()).unwrap_or("EUR");
            let fmt = cur_formats
                .get(&acc_cur.to_ascii_uppercase())
                .unwrap_or(&money_fmt);
            let cat_name = tx
                .category_id
                .and_then(|cid| cat_map.get(&cid))
                .map(String::as_str)
                .unwrap_or("");
            let bal_cents = balances.get(&tx.id).copied().unwrap_or(0);

            for (col_idx, col_key) in selected_cols.iter().enumerate() {
                let c = col_idx as u16;
                match *col_key {
                    "date" => {
                        ws.write_string(row, c, sanitize_csv_cell(&tx.date))
                            .map_err(|e| MoneyError::Io(e.to_string()))?;
                    }
                    "account" => {
                        ws.write_string(row, c, sanitize_csv_cell(acc_name))
                            .map_err(|e| MoneyError::Io(e.to_string()))?;
                    }
                    "payee" => {
                        ws.write_string(row, c, sanitize_csv_cell(&tx.payee))
                            .map_err(|e| MoneyError::Io(e.to_string()))?;
                    }
                    "category" => {
                        ws.write_string(row, c, sanitize_csv_cell(cat_name))
                            .map_err(|e| MoneyError::Io(e.to_string()))?;
                    }
                    "status" => {
                        ws.write_string(row, c, tx.status.as_str())
                            .map_err(|e| MoneyError::Io(e.to_string()))?;
                    }
                    "amount" => {
                        ws.write_number_with_format(row, c, tx.amount_cents as f64 / 100.0, fmt)
                            .map_err(|e| MoneyError::Io(e.to_string()))?;
                    }
                    "balance" => {
                        ws.write_number_with_format(row, c, bal_cents as f64 / 100.0, fmt)
                            .map_err(|e| MoneyError::Io(e.to_string()))?;
                    }
                    _ => {}
                }
            }
        }
    }

    // Sheet 3: Riepilogo Categorie
    {
        let ws = workbook.add_worksheet();
        ws.set_name("Riepilogo Categorie")
            .map_err(|e| MoneyError::Io(e.to_string()))?;
        let headers = [
            "Categoria",
            "Tipo",
            "Totale Entrate",
            "Totale Uscite",
            "Numero Movimenti",
        ];
        for (col, h) in headers.iter().enumerate() {
            ws.write_string_with_format(0, col as u16, *h, &header_fmt)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
        }

        let mut agg: HashMap<Option<i64>, (i128, i128, usize)> = HashMap::new();
        for tx in &transactions {
            if tx.transfer_peer_id.is_some() {
                continue;
            }
            let entry = agg.entry(tx.category_id).or_insert((0, 0, 0));
            if tx.amount_cents >= 0 {
                entry.0 += tx.amount_cents as i128;
            } else {
                entry.1 += tx.amount_cents.unsigned_abs() as i128;
            }
            entry.2 = entry.2.saturating_add(1);
        }

        let mut row_idx = 1u32;
        for cat in &categories {
            let (inc, exp, cnt) = agg.get(&Some(cat.id)).copied().unwrap_or((0, 0, 0));
            ws.write_string(row_idx, 0, sanitize_csv_cell(&cat.name))
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_string(row_idx, 1, cat.kind.as_str())
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_number_with_format(row_idx, 2, inc as f64 / 100.0, &money_fmt)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_number_with_format(row_idx, 3, exp as f64 / 100.0, &money_fmt)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_number(row_idx, 4, cnt as f64)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            row_idx += 1;
        }
        if let Some((inc, exp, cnt)) = agg.get(&None).copied() {
            ws.write_string(row_idx, 0, "Senza categoria")
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_string(row_idx, 1, "unassigned")
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_number_with_format(row_idx, 2, inc as f64 / 100.0, &money_fmt)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_number_with_format(row_idx, 3, exp as f64 / 100.0, &money_fmt)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
            ws.write_number(row_idx, 4, cnt as f64)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
        }
    }

    let bytes = workbook
        .save_to_buffer()
        .map_err(|e| MoneyError::Io(format!("Generazione Excel in memoria fallita: {e}")))?;
    crypto::atomic_write_bytes(output_path, &bytes)?;

    Ok(ExportResult {
        path: output_path.to_string_lossy().to_string(),
        rows_exported: transactions.len(),
    })
}
