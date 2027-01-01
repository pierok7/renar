use std::collections::HashMap;
use std::path::Path;

use chrono::NaiveDate;
use rusqlite::Connection;

use crate::crypto;
use crate::db::{self, TransactionFilter};
use crate::error::{MoneyError, MoneyResult};

use super::{
    column_header_it, compute_running_balances, format_cents_with_currency, resolve_export_columns,
    sanitize_csv_cell, ExportResult, MAX_IMPORT_BYTES, MAX_IMPORT_COLS, MAX_IMPORT_ROWS,
};

/// Exports movements to CSV in memory and writes atomically with `0o600` permissions (`MEDIO-1`).
pub fn export_csv(
    conn: &Connection,
    output_path: &Path,
    filter: Option<TransactionFilter>,
    account_id: Option<i64>,
    columns: Option<Vec<String>>,
) -> MoneyResult<ExportResult> {
    let accounts = db::list_accounts(conn, true)?;
    let categories = db::list_categories(conn)?;
    let acc_map: HashMap<i64, &db::Account> = accounts.iter().map(|a| (a.id, a)).collect();
    let cat_map: HashMap<i64, String> = categories.into_iter().map(|c| (c.id, c.name)).collect();

    let mut effective_filter = filter.unwrap_or(TransactionFilter {
        account_id: None,
        category_id: None,
        status: None,
        start_date: None,
        end_date: None,
        search: None,
        limit: None,
        offset: None,
    });
    if account_id.is_some() {
        effective_filter.account_id = account_id;
    }

    let selected_cols = resolve_export_columns(columns.as_deref());
    let balances = compute_running_balances(conn, &accounts, effective_filter.account_id)?;
    let transactions = db::list_transactions(conn, effective_filter)?;

    let mut buffer: Vec<u8> = Vec::new();
    {
        let mut wtr = csv::WriterBuilder::new()
            .delimiter(b';')
            .from_writer(&mut buffer);

        let headers: Vec<&str> = selected_cols.iter().map(|c| column_header_it(c)).collect();
        wtr.write_record(&headers)
            .map_err(|e| MoneyError::Io(e.to_string()))?;

        for tx in &transactions {
            let acc_opt = acc_map.get(&tx.account_id).copied();
            let acc_name = acc_opt.map(|a| a.name.as_str()).unwrap_or("");
            let acc_cur = acc_opt.map(|a| a.currency.as_str()).unwrap_or("EUR");
            let cat_name = tx
                .category_id
                .and_then(|cid| cat_map.get(&cid))
                .map(String::as_str)
                .unwrap_or("");
            let bal_cents = balances.get(&tx.id).copied().unwrap_or(0);

            let safe_acc = sanitize_csv_cell(acc_name);
            let safe_cat = sanitize_csv_cell(cat_name);
            let safe_payee = sanitize_csv_cell(&tx.payee);
            let amount_str = format_cents_with_currency(tx.amount_cents, acc_cur);
            let balance_str = format_cents_with_currency(bal_cents, acc_cur);

            let row: Vec<&str> = selected_cols
                .iter()
                .map(|col_key| match *col_key {
                    "date" => tx.date.as_str(),
                    "account" => safe_acc.as_str(),
                    "payee" => safe_payee.as_str(),
                    "category" => safe_cat.as_str(),
                    "status" => tx.status.as_str(),
                    "amount" => amount_str.as_str(),
                    "balance" => balance_str.as_str(),
                    _ => "",
                })
                .collect();

            wtr.write_record(&row)
                .map_err(|e| MoneyError::Io(e.to_string()))?;
        }

        wtr.flush().map_err(|e| MoneyError::Io(e.to_string()))?;
    }

    crypto::atomic_write_bytes(output_path, &buffer)?;

    Ok(ExportResult {
        path: output_path.to_string_lossy().to_string(),
        rows_exported: transactions.len(),
    })
}

pub(crate) fn detect_delimiter(sample: &str) -> u8 {
    let first_line = sample.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let semi_count = first_line.matches(';').count();
    let comma_count = first_line.matches(',').count();
    let tab_count = first_line.matches('\t').count();
    let pipe_count = first_line.matches('|').count();
    let mut best = (b';', semi_count);
    for (delim, cnt) in [(b',', comma_count), (b'\t', tab_count), (b'|', pipe_count)] {
        if cnt > best.1 {
            best = (delim, cnt);
        }
    }
    if best.1 > 0 {
        best.0
    } else {
        b','
    }
}

pub(crate) fn parse_delimiter(raw: Option<&str>, content: &str) -> MoneyResult<u8> {
    match raw {
        Some(d) if !d.is_empty() => match d {
            ";" => Ok(b';'),
            "," => Ok(b','),
            "\t" => Ok(b'\t'),
            "|" => Ok(b'|'),
            _ => Err(MoneyError::Validation(format!(
                "Delimitatore CSV non valido '{d}': valori ammessi ';', ',', '\\t', '|'"
            ))),
        },
        _ => Ok(detect_delimiter(content)),
    }
}

/// Decodes a single Windows-1252 (CP1252) byte to its Unicode char.
fn cp1252_byte_to_char(b: u8) -> char {
    match b {
        0x80 => '\u{20AC}', // €
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        _ => b as char,
    }
}

/// Decodes raw bytes as UTF-8 (stripping BOM) with Windows-1252 fallback (`ALTO-4`).
pub(crate) fn decode_bytes_utf8_or_cp1252(raw: &[u8]) -> String {
    let bytes = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw);
    let mut text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().copied().map(cp1252_byte_to_char).collect(),
    };
    if let Some(stripped) = text.strip_prefix('\u{FEFF}') {
        text = stripped.to_string();
    }
    text
}

/// Reads a CSV/TXT file into a rectangular vector of trimmed string cells,
/// enforcing regular-file (O_NOFOLLOW + fstat), byte-size, column-count, and row-count limits.
pub(crate) fn read_csv_table(
    file_path: &Path,
    delimiter_override: Option<&str>,
) -> MoneyResult<(String, Vec<Vec<String>>)> {
    let raw_bytes = crypto::read_regular_file_bounded(file_path, MAX_IMPORT_BYTES)?;
    let content = decode_bytes_utf8_or_cp1252(&raw_bytes);
    let delim = parse_delimiter(delimiter_override, &content)?;

    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delim)
        .has_headers(false)
        .flexible(true)
        .from_reader(content.as_bytes());

    let mut all_rows: Vec<Vec<String>> = Vec::new();
    let mut non_empty_count = 0usize;
    for rec in rdr.records() {
        let record = rec.map_err(|e| MoneyError::Io(format!("Errore parsing CSV: {e}")))?;
        let row: Vec<String> = record.iter().map(|s| s.trim().to_string()).collect();
        if row.len() > MAX_IMPORT_COLS {
            return Err(MoneyError::Validation(format!(
                "Il file CSV supera il limite massimo di {MAX_IMPORT_COLS} colonne"
            )));
        }
        if row.iter().any(|c| !c.is_empty()) {
            non_empty_count += 1;
            if non_empty_count > MAX_IMPORT_ROWS {
                return Err(MoneyError::Validation(format!(
                    "Il file CSV supera il limite massimo di {MAX_IMPORT_ROWS} righe"
                )));
            }
        } else if all_rows.len() > MAX_IMPORT_ROWS.saturating_mul(4) {
            return Err(MoneyError::Validation(format!(
                "Il file CSV contiene troppe righe (limite sicurezza {})",
                MAX_IMPORT_ROWS.saturating_mul(4)
            )));
        }
        all_rows.push(row);
    }

    Ok(((delim as char).to_string(), all_rows))
}

pub(crate) fn normalize_payee(payee: &str) -> String {
    payee
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Converts an Excel 1900-system serial date number (`1..=2958465`, supporting fractional
/// parts and handling the 1900 leap-year bug) into an ISO `YYYY-MM-DD` string (`ALTO-3`).
pub(crate) fn excel_serial_to_date(serial: f64) -> Option<String> {
    if !serial.is_finite() || serial < 1.0 || serial > 2_958_465.0 {
        return None;
    }
    let days = serial.floor() as i64;
    // Excel 1900 date system:
    // - 1..=59  => 1899-12-31 + days (1 = 1900-01-01, 59 = 1900-02-28)
    // - 60      => fictitious 1900-02-29 (Lotus 1-2-3 leap-year bug) -> rejected
    // - 61..=   => 1899-12-30 + days (61 = 1900-03-01, 46037 = 2026-01-15)
    let date = if days <= 59 {
        NaiveDate::from_ymd_opt(1899, 12, 31)? + chrono::Duration::days(days)
    } else if days == 60 {
        return None;
    } else {
        NaiveDate::from_ymd_opt(1899, 12, 30)? + chrono::Duration::days(days)
    };
    Some(date.format("%Y-%m-%d").to_string())
}

/// Parses a date string in ISO (including ISO timestamps with time), European (`DD/MM`),
/// US (`MM/DD`), or valid Excel serial number (`1..=2958465`) formats.
/// Checks European `DD/MM` before US `MM/DD`.
pub fn parse_flexible_date(raw: &str) -> MoneyResult<String> {
    use chrono::Datelike;

    let s = raw.trim();

    // ISO date with optional time suffix: "YYYY-MM-DDTHH:MM:SS..." or "YYYY-MM-DD HH:MM:SS..."
    if s.len() > 10 {
        if let Some(prefix) = s.get(..10) {
            let bytes = s.as_bytes();
            if prefix.is_ascii()
                && prefix.as_bytes()[4] == b'-'
                && prefix.as_bytes()[7] == b'-'
                && matches!(bytes[10], b'T' | b't' | b' ')
            {
                if let Ok(d) = NaiveDate::parse_from_str(prefix, "%Y-%m-%d") {
                    if d.year() >= 1000 {
                        return Ok(d.format("%Y-%m-%d").to_string());
                    }
                }
            }
        }
    }

    // 4-digit year formats first; require year >= 1000 so chrono's `%Y` does not
    // silently parse 2-digit years like "26" as "0026".
    for fmt in [
        "%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y", "%d.%m.%Y", "%Y/%m/%d", "%m/%d/%Y",
    ] {
        if let Ok(d) = NaiveDate::parse_from_str(s, fmt) {
            if d.year() >= 1000 {
                return Ok(d.format("%Y-%m-%d").to_string());
            }
        }
    }
    // 2-digit year formats (EU DD/MM before US MM/DD)
    for fmt in ["%d/%m/%y", "%d-%m-%y", "%d.%m.%y", "%m/%d/%y"] {
        if let Ok(d) = NaiveDate::parse_from_str(s, fmt) {
            return Ok(d.format("%Y-%m-%d").to_string());
        }
    }

    // Excel serial date numbers (unsigned digits with optional single '.' fractional part)
    if !s.is_empty()
        && !s.starts_with('-')
        && s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && s.bytes().filter(|&b| b == b'.').count() <= 1
        && s.bytes().any(|b| b.is_ascii_digit())
    {
        if let Ok(serial) = s.parse::<f64>() {
            if let Some(iso) = excel_serial_to_date(serial) {
                return Ok(iso);
            }
        }
    }

    Err(MoneyError::Validation(format!(
        "Formato data non riconosciuto: '{s}'"
    )))
}

fn strip_known_currency_codes(input: &str) -> String {
    let mut s = input.trim();
    const CODES: &[&str] = &["EUR", "USD", "GBP", "CHF"];
    loop {
        let upper = s.to_ascii_uppercase();
        let mut changed = false;
        for code in CODES {
            if upper.starts_with(code) {
                s = s[code.len()..].trim();
                changed = true;
                break;
            }
            if upper.ends_with(code) {
                s = s[..s.len() - code.len()].trim();
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    s.to_string()
}

fn is_valid_thousands_grouped(s: &str, sep: char) -> bool {
    let parts: Vec<&str> = s.split(sep).collect();
    if parts.len() < 2 {
        return false;
    }
    let first = parts[0];
    if first.is_empty() || first == "0" || first.starts_with('0') || first.len() > 3 {
        return false;
    }
    parts[1..].iter().all(|g| g.len() == 3)
}

/// Strictly parses an amount string (e.g. `"-1.234,56"`, `"1234.56"`, `"€ 45,90"`, `"EUR 12,50"`)
/// into integer cents without floating-point arithmetic.
/// - Treats a single separator (`.` or `,`) as a thousands separator ONLY when the integer part
///   is non-zero (`!= "0"`, no leading zero, 1..=3 digits) and every subsequent group has
///   exactly 3 digits (e.g. `1.234`, `1.234.567`, `1,234,567`).
/// - When the fractional part has more than 2 digits (e.g. `"0.500"`, `"3.333333"`, `"-0.005"`,
///   `"1,234.567"`), rounds explicitly **half-away-from-zero** to integer cents.
pub fn parse_amount_to_cents(raw: &str) -> MoneyResult<i64> {
    let no_sym = raw
        .trim()
        .replace(['€', '$', '£', ' ', '\u{00A0}'], "");
    let mut s = strip_known_currency_codes(&no_sym);
    if s.is_empty() {
        return Err(MoneyError::Validation("Importo vuoto".to_string()));
    }

    let negative = if let Some(rest) = s.strip_prefix('-').or_else(|| s.strip_prefix('\u{2212}')) {
        s = rest.to_string();
        true
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest.to_string();
        false
    } else {
        false
    };

    if s.is_empty() {
        return Err(MoneyError::Validation(format!("Importo non valido: '{raw}'")));
    }

    // Strict allowlist: only ASCII digits, '.', and ',' may remain (no letters, extra signs, etc.)
    if !s.bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b',') {
        return Err(MoneyError::Validation(format!(
            "Importo non valido '{raw}': contiene caratteri non ammessi"
        )));
    }

    if !s.bytes().any(|b| b.is_ascii_digit()) {
        return Err(MoneyError::Validation(format!(
            "Importo non valido '{raw}': nessuna cifra presente"
        )));
    }

    // NUOVO-BASSO-3: reject consecutive separator characters ("..", ",,", ".,", ",.")
    if s.as_bytes()
        .windows(2)
        .any(|w| (w[0] == b'.' || w[0] == b',') && (w[1] == b'.' || w[1] == b','))
    {
        return Err(MoneyError::Validation(format!(
            "Importo non valido '{raw}': separatori consecutivi non ammessi"
        )));
    }

    let last_dot = s.rfind('.');
    let last_comma = s.rfind(',');

    let (int_part_raw, frac_part_raw) = match (last_dot, last_comma) {
        (Some(d), Some(c)) => {
            if c > d {
                // Italian: 1.234,56
                let after = &s[c + 1..];
                if after.contains(',') {
                    return Err(MoneyError::Validation(format!("Importo non valido: '{raw}'")));
                }
                (&s[..c], after)
            } else {
                // US: 1,234.567
                let after = &s[d + 1..];
                if after.contains('.') {
                    return Err(MoneyError::Validation(format!("Importo non valido: '{raw}'")));
                }
                (&s[..d], after)
            }
        }
        (None, Some(_)) => {
            let count = s.matches(',').count();
            if is_valid_thousands_grouped(&s, ',') {
                (s.as_str(), "")
            } else if count == 1 {
                let c = s.rfind(',').unwrap();
                (&s[..c], &s[c + 1..])
            } else {
                return Err(MoneyError::Validation(format!(
                    "Importo non valido '{raw}': separatori migliaia incoerenti"
                )));
            }
        }
        (Some(_), None) => {
            let count = s.matches('.').count();
            if is_valid_thousands_grouped(&s, '.') {
                (s.as_str(), "")
            } else if count == 1 {
                let d = s.rfind('.').unwrap();
                (&s[..d], &s[d + 1..])
            } else {
                return Err(MoneyError::Validation(format!(
                    "Importo non valido '{raw}': separatori migliaia incoerenti"
                )));
            }
        }
        (None, None) => (s.as_str(), ""),
    };

    // Fractional part must consist exclusively of digits
    if !frac_part_raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(MoneyError::Validation(format!(
            "Importo non valido '{raw}': parte decimale malformata"
        )));
    }

    let int_digits: String = int_part_raw.chars().filter(|c| c.is_ascii_digit()).collect();
    let int_val: i64 = if int_digits.is_empty() {
        0
    } else {
        int_digits
            .parse::<i64>()
            .map_err(|_| MoneyError::Validation(format!("Importo non valido: '{raw}'")))?
    };

    // Explicit half-away-from-zero rounding to integer cents (pure integer arithmetic).
    let frac_bytes = frac_part_raw.as_bytes();
    let frac_val: i64 = match frac_bytes.len() {
        0 => 0,
        1 => (frac_bytes[0] - b'0') as i64 * 10,
        2 => (frac_bytes[0] - b'0') as i64 * 10 + (frac_bytes[1] - b'0') as i64,
        _ => {
            let base = (frac_bytes[0] - b'0') as i64 * 10 + (frac_bytes[1] - b'0') as i64;
            let round_up = frac_bytes[2] >= b'5';
            base + i64::from(round_up)
        }
    };

    let total = int_val
        .checked_mul(100)
        .and_then(|v| v.checked_add(frac_val))
        .ok_or_else(|| MoneyError::Validation(format!("Overflow importo: '{raw}'")))?;

    if negative {
        total
            .checked_neg()
            .ok_or_else(|| MoneyError::Validation(format!("Overflow importo: '{raw}'")))
    } else {
        Ok(total)
    }
}
