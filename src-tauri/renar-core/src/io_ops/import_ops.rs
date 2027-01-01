use std::collections::{HashMap, HashSet};
use std::path::Path;

use chrono::Utc;
use rusqlite::Connection;

use crate::db::{
    self, validate_max_len, TransactionFilter, TransactionStatus, MAX_NOTES_LEN, MAX_PAYEE_LEN,
};
use crate::error::{MoneyError, MoneyResult};

use super::csv_ops::{normalize_payee, parse_amount_to_cents, parse_flexible_date, read_csv_table};
use super::pdf_ops::read_pdf_table;
use super::spreadsheet_ops::read_spreadsheet_table;
use super::{ImportColumnMapping, ImportPreview, ImportRequest, ImportResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImportFormat {
    Csv,
    Xls,
    Xlsx,
    Pdf,
}

impl ImportFormat {
    fn from_path(path: &Path) -> MoneyResult<Self> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "csv" | "txt" => Ok(Self::Csv),
            "xls" => Ok(Self::Xls),
            "xlsx" => Ok(Self::Xlsx),
            "pdf" => Ok(Self::Pdf),
            _ => Err(MoneyError::Validation(format!(
                "Formato file non supportato: '.{ext}'. Formati ammessi: CSV, TXT, XLS, XLSX, PDF"
            ))),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xls => "xls",
            Self::Xlsx => "xlsx",
            Self::Pdf => "pdf",
        }
    }
}

const MAX_IMPORT_ERRORS: usize = 100;
const MAX_ERROR_RAW_CHARS: usize = 64;

fn truncate_error_snippet(raw: &str) -> String {
    if raw.chars().count() <= MAX_ERROR_RAW_CHARS {
        raw.to_string()
    } else {
        let s: String = raw.chars().take(MAX_ERROR_RAW_CHARS).collect();
        format!("{s}…")
    }
}

fn push_capped_error(errors: &mut Vec<String>, suppressed: &mut usize, msg: String) {
    if errors.len() < MAX_IMPORT_ERRORS {
        errors.push(msg);
    } else {
        *suppressed += 1;
    }
}

fn is_empty_row(row: &[String]) -> bool {
    row.iter().all(|c| c.trim().is_empty())
}

fn is_blank_amount_cell(raw: &str) -> bool {
    matches!(raw.trim(), "" | "-" | "--" | "—" | "\u{2013}")
}

/// Normalizes raw CSV rows identically for both `preview_import` and `execute_import` (`ALTO-2`):
/// strips empty rows first (counting `skipped_empty`) before removing the optional header row
/// and indexing `data_idx` for `excluded_row_indices`.
fn normalize_csv_rows(all_rows: Vec<Vec<String>>) -> (Vec<Vec<String>>, usize) {
    let mut non_empty = Vec::with_capacity(all_rows.len());
    let mut skipped_empty = 0usize;
    for row in all_rows {
        if is_empty_row(&row) {
            skipped_empty += 1;
        } else {
            non_empty.push(row);
        }
    }
    (non_empty, skipped_empty)
}

fn validate_mapping(mapping: &ImportColumnMapping) -> MoneyResult<()> {
    if mapping.income_col.is_none() && mapping.expense_col.is_none() {
        return Err(MoneyError::Validation(
            "Selezionare almeno una colonna tra Entrate e Uscite".to_string(),
        ));
    }
    if let (Some(inc), Some(exp)) = (mapping.income_col, mapping.expense_col) {
        if inc == exp {
            return Err(MoneyError::Validation(
                "Le colonne Entrate e Uscite devono essere diverse".to_string(),
            ));
        }
    }
    Ok(())
}

fn validate_date_range(
    date_from: Option<&str>,
    date_to: Option<&str>,
) -> MoneyResult<(Option<String>, Option<String>)> {
    let from = match date_from.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(parse_flexible_date(raw)?),
        None => None,
    };
    let to = match date_to.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(parse_flexible_date(raw)?),
        None => None,
    };
    if let (Some(ref f), Some(ref t)) = (&from, &to) {
        if f > t {
            return Err(MoneyError::Validation(format!(
                "Intervallo date non valido: '{f}' è successiva a '{t}'"
            )));
        }
    }
    Ok((from, to))
}

/// Previews a CSV, Excel (`.xls`/`.xlsx`), or PDF bank statement.
/// For CSV/XLS/XLSX returns up to 10 non-empty sample rows; for PDF returns all extracted transaction rows.
pub fn preview_import(
    file_path: &Path,
    sheet_name: Option<&str>,
    delimiter: Option<&str>,
) -> MoneyResult<ImportPreview> {
    let format = ImportFormat::from_path(file_path)?;

    match format {
        ImportFormat::Csv => {
            let (detected_delim, all_rows) = read_csv_table(file_path, delimiter)?;
            let (non_empty, _skipped_empty) = normalize_csv_rows(all_rows);
            if non_empty.is_empty() {
                return Err(MoneyError::Validation("Il file CSV è vuoto".to_string()));
            }
            let headers = non_empty[0].clone();
            let sample_rows: Vec<Vec<String>> = non_empty.iter().skip(1).take(10).cloned().collect();
            let total_rows = non_empty.len().saturating_sub(1);

            Ok(ImportPreview {
                format: format.as_str().to_string(),
                delimiter: Some(detected_delim),
                sheets: Vec::new(),
                selected_sheet: None,
                headers,
                sample_rows,
                total_rows,
                detected_period_start: None,
                detected_period_end: None,
                detected_period_kind: None,
                warnings: Vec::new(),
            })
        }
        ImportFormat::Xls | ImportFormat::Xlsx => {
            let table = read_spreadsheet_table(file_path, sheet_name)?;
            if table.rows.is_empty() {
                return Err(MoneyError::Validation(format!(
                    "Il foglio '{}' è vuoto",
                    table.selected_sheet
                )));
            }
            let headers = table.rows[0].clone();
            let sample_rows: Vec<Vec<String>> =
                table.rows.iter().skip(1).take(10).cloned().collect();
            let total_rows = table.rows.len().saturating_sub(1);

            Ok(ImportPreview {
                format: table.format,
                delimiter: None,
                sheets: table.sheets,
                selected_sheet: Some(table.selected_sheet),
                headers,
                sample_rows,
                total_rows,
                detected_period_start: None,
                detected_period_end: None,
                detected_period_kind: None,
                warnings: table.warnings,
            })
        }
        ImportFormat::Pdf => {
            let table = read_pdf_table(file_path)?;
            let total_rows = table.rows.len();

            Ok(ImportPreview {
                format: format.as_str().to_string(),
                delimiter: None,
                sheets: Vec::new(),
                selected_sheet: None,
                headers: table.headers,
                sample_rows: table.rows,
                total_rows,
                detected_period_start: table.detected_period_start,
                detected_period_end: table.detected_period_end,
                detected_period_kind: table.detected_period_kind,
                warnings: table.warnings,
            })
        }
    }
}

fn resolve_amount_cents(
    row: &[String],
    mapping: &ImportColumnMapping,
) -> MoneyResult<i64> {
    let raw_inc = mapping
        .income_col
        .and_then(|c| row.get(c))
        .map(|s| s.trim())
        .unwrap_or("");
    let raw_exp = mapping
        .expense_col
        .and_then(|c| row.get(c))
        .map(|s| s.trim())
        .unwrap_or("");

    let inc_val = if is_blank_amount_cell(raw_inc) {
        None
    } else {
        Some(parse_amount_to_cents(raw_inc)?)
    };
    let exp_val = if is_blank_amount_cell(raw_exp) {
        None
    } else {
        Some(parse_amount_to_cents(raw_exp)?)
    };

    let inc_nz = inc_val.filter(|v| *v != 0);
    let exp_nz = exp_val.filter(|v| *v != 0);

    match (inc_nz, exp_nz) {
        (Some(_), Some(_)) => Err(MoneyError::Validation(
            "Riga ambigua: sia Entrate sia Uscite sono valorizzate".to_string(),
        )),
        (Some(v), None) => v
            .checked_abs()
            .ok_or_else(|| MoneyError::Validation("Overflow importo Entrate".to_string())),
        (None, Some(v)) => v
            .checked_abs()
            .and_then(|a| a.checked_neg())
            .ok_or_else(|| MoneyError::Validation("Overflow importo Uscite".to_string())),
        (None, None) => Err(MoneyError::Validation(
            "Importo mancante o pari a zero".to_string(),
        )),
    }
}

/// Executes an atomic import of transactions from CSV, Excel (`.xls`/`.xlsx`), or PDF.
///
/// Convention for `excluded_row_indices`: 0-based index into the **data rows**
/// (i.e., after stripping the header row when `has_header == true` for CSV/XLS/XLSX;
/// for PDF all returned rows are already pure transaction data rows so index 0 is
/// always the first extracted movement).
pub fn execute_import(conn: &mut Connection, req: ImportRequest) -> MoneyResult<ImportResult> {
    let path = Path::new(&req.file_path);
    let format = ImportFormat::from_path(path)?;
    validate_mapping(&req.mapping)?;
    let (date_from, date_to) =
        validate_date_range(req.date_from.as_deref(), req.date_to.as_deref())?;
    let _ = db::get_account(conn, req.account_id)?;

    let (data_rows, row_num_offset, initial_skipped_empty): (Vec<Vec<String>>, usize, usize) =
        match format {
            ImportFormat::Csv => {
                let (_delim, raw_rows) = read_csv_table(path, req.delimiter.as_deref())?;
                let (mut rows, skipped_empty_csv) = normalize_csv_rows(raw_rows);
                if req.has_header && !rows.is_empty() {
                    rows.remove(0);
                    (rows, 2, skipped_empty_csv)
                } else {
                    (rows, 1, skipped_empty_csv)
                }
            }
            ImportFormat::Xls | ImportFormat::Xlsx => {
                let table = read_spreadsheet_table(path, req.sheet_name.as_deref())?;
                let mut rows = table.rows;
                if req.has_header && !rows.is_empty() {
                    rows.remove(0);
                    (rows, 2, 0)
                } else {
                    (rows, 1, 0)
                }
            }
            ImportFormat::Pdf => {
                let table = read_pdf_table(path)?;
                (table.rows, 1, 0)
            }
        };

    let excluded: HashSet<usize> = req
        .excluded_row_indices
        .unwrap_or_default()
        .into_iter()
        .collect();

    // Build deduplication count map ONLY from pre-existing DB rows (`MEDIO-10`):
    // this prevents skipping legitimate repeated movements inside the same file
    // while still skipping rows already present in the database across re-imports.
    let existing = db::list_transactions(
        conn,
        TransactionFilter {
            account_id: Some(req.account_id),
            category_id: None,
            status: None,
            start_date: None,
            end_date: None,
            search: None,
            limit: None,
            offset: None,
        },
    )?;

    let mut db_counts: HashMap<(String, i64, String), usize> = HashMap::new();
    for t in existing {
        let key = (t.date, t.amount_cents, normalize_payee(&t.payee));
        *db_counts.entry(key).or_insert(0) += 1;
    }

    let categories = db::list_categories(conn)?;
    let cat_by_name: HashMap<String, i64> = categories
        .into_iter()
        .map(|c| (c.name.trim().to_lowercase(), c.id))
        .collect();

    let mut imported_count = 0usize;
    let mut skipped_duplicates = 0usize;
    let mut skipped_out_of_period = 0usize;
    let mut skipped_empty = initial_skipped_empty;
    let mut errors = Vec::new();
    let mut suppressed_errors = 0usize;
    let created_at = Utc::now().to_rfc3339();

    let tx = conn.transaction()?;
    {
        let mut insert_stmt = tx.prepare_cached(
            "INSERT INTO transactions (account_id, category_id, amount_cents, date, payee, notes, status, transfer_peer_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8)",
        )?;

        for (data_idx, record) in data_rows.iter().enumerate() {
            let row_num = data_idx + row_num_offset;

            if is_empty_row(record) {
                skipped_empty += 1;
                continue;
            }

            if excluded.contains(&data_idx) {
                continue;
            }

            let raw_date = record
                .get(req.mapping.date_col)
                .map(|s| s.trim())
                .unwrap_or("");
            let raw_payee = record
                .get(req.mapping.payee_col)
                .map(|s| s.trim())
                .unwrap_or("");

            let date = match parse_flexible_date(raw_date) {
                Ok(d) => d,
                Err(_) => {
                    push_capped_error(
                        &mut errors,
                        &mut suppressed_errors,
                        format!(
                            "Riga {row_num}: formato data non riconosciuto '{}'",
                            truncate_error_snippet(raw_date)
                        ),
                    );
                    continue;
                }
            };

            if let Some(ref from) = date_from {
                if &date < from {
                    skipped_out_of_period += 1;
                    continue;
                }
            }
            if let Some(ref to) = date_to {
                if &date > to {
                    skipped_out_of_period += 1;
                    continue;
                }
            }

            let amount_cents = match resolve_amount_cents(record, &req.mapping) {
                Ok(a) => a,
                Err(e) => {
                    push_capped_error(
                        &mut errors,
                        &mut suppressed_errors,
                        format!("Riga {row_num}: {}", truncate_error_snippet(&e.to_string())),
                    );
                    continue;
                }
            };

            if raw_payee.is_empty() {
                push_capped_error(
                    &mut errors,
                    &mut suppressed_errors,
                    format!("Riga {row_num}: il beneficiario/descrizione non può essere vuoto"),
                );
                continue;
            }

            if let Err(e) = validate_max_len("Il beneficiario", raw_payee, MAX_PAYEE_LEN) {
                push_capped_error(
                    &mut errors,
                    &mut suppressed_errors,
                    format!("Riga {row_num}: {}", truncate_error_snippet(&e.to_string())),
                );
                continue;
            }

            let notes = req
                .mapping
                .notes_col
                .and_then(|c| record.get(c))
                .map(|s| s.trim())
                .unwrap_or("")
                .to_string();
            if let Err(e) = validate_max_len("Le note", &notes, MAX_NOTES_LEN) {
                push_capped_error(
                    &mut errors,
                    &mut suppressed_errors,
                    format!("Riga {row_num}: {}", truncate_error_snippet(&e.to_string())),
                );
                continue;
            }

            let dedup_key = (date.clone(), amount_cents, normalize_payee(raw_payee));
            if let Some(remaining) = db_counts.get_mut(&dedup_key) {
                if *remaining > 0 {
                    *remaining -= 1;
                    skipped_duplicates += 1;
                    continue;
                }
            }

            let category_id = req
                .mapping
                .category_col
                .and_then(|c| record.get(c))
                .map(|s| s.trim().to_lowercase())
                .and_then(|name| cat_by_name.get(&name).copied());

            insert_stmt.execute(rusqlite::params![
                req.account_id,
                category_id,
                amount_cents,
                date,
                raw_payee,
                notes,
                TransactionStatus::Unverified.as_str(),
                created_at
            ])?;
            imported_count += 1;
        }
    }

    tx.commit()?;

    if suppressed_errors > 0 {
        errors.push(format!(
            "... e altri {suppressed_errors} errori omessi (limite massimo {MAX_IMPORT_ERRORS} messaggi)."
        ));
    }

    Ok(ImportResult {
        imported_count,
        skipped_duplicates,
        skipped_out_of_period,
        skipped_empty,
        errors,
    })
}
