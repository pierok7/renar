use std::io::Cursor;
use std::path::Path;

use calamine::{Data, DataRef, Reader, Xls, XlsOptions, Xlsx};

use crate::crypto;
use crate::error::{MoneyError, MoneyResult};

use super::csv_ops::excel_serial_to_date;
use super::{MAX_IMPORT_BYTES, MAX_IMPORT_COLS, MAX_IMPORT_ROWS};

pub(crate) const MAX_XLSX_ENTRIES: usize = 1024;
pub(crate) const MAX_XLSX_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const MAX_XLSX_SHEETS: usize = 64;
pub(crate) const MAX_XLS_CELLS: usize = MAX_IMPORT_ROWS * 64;

pub(crate) struct SpreadsheetTable {
    pub format: String,
    pub sheets: Vec<String>,
    pub selected_sheet: String,
    pub rows: Vec<Vec<String>>,
    pub warnings: Vec<String>,
}

/// Validates an `.xlsx` ZIP archive's Central Directory without decompressing any entry (`ALTO-1`).
/// Rejects archives with > `MAX_XLSX_ENTRIES` entries or total uncompressed size > `MAX_XLSX_UNCOMPRESSED_BYTES`.
pub(crate) fn validate_xlsx_zip_bounds(bytes: &[u8]) -> MoneyResult<()> {
    const EOCD_SIG: &[u8; 4] = b"PK\x05\x06";
    const CD_SIG: &[u8; 4] = b"PK\x01\x02";
    const ZIP64_LOCATOR_SIG: &[u8; 4] = b"PK\x06\x07";
    const MIN_EOCD_LEN: usize = 22;
    const MAX_COMMENT_LEN: usize = 65_535;

    if bytes.len() < MIN_EOCD_LEN {
        return Err(MoneyError::Validation(
            "Archivio XLSX non valido o troncato".to_string(),
        ));
    }

    let search_start = bytes.len().saturating_sub(MIN_EOCD_LEN + MAX_COMMENT_LEN);
    let eocd_pos = (search_start..=bytes.len() - MIN_EOCD_LEN)
        .rev()
        .find(|&i| {
            if &bytes[i..i + 4] != EOCD_SIG {
                return false;
            }
            let comment_len = u16::from_le_bytes([bytes[i + 20], bytes[i + 21]]) as usize;
            i.checked_add(MIN_EOCD_LEN)
                .and_then(|p| p.checked_add(comment_len))
                == Some(bytes.len())
        })
        .ok_or_else(|| {
            MoneyError::Validation(
                "Archivio XLSX non valido (directory centrale mancante o EOCD incoerente)"
                    .to_string(),
            )
        })?;

    if eocd_pos >= 20 && &bytes[eocd_pos - 20..eocd_pos - 16] == ZIP64_LOCATOR_SIG {
        return Err(MoneyError::Validation(
            "Archivio XLSX ZIP64 non supportato per limiti di sicurezza".to_string(),
        ));
    }

    let eocd = &bytes[eocd_pos..];
    let disk_number = u16::from_le_bytes([eocd[4], eocd[5]]);
    let cd_disk = u16::from_le_bytes([eocd[6], eocd[7]]);
    let entries_on_disk = u16::from_le_bytes([eocd[8], eocd[9]]) as usize;
    let total_entries = u16::from_le_bytes([eocd[10], eocd[11]]) as usize;
    let cd_size = u32::from_le_bytes([eocd[12], eocd[13], eocd[14], eocd[15]]) as usize;
    let cd_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as usize;

    // Reject multi-disk archives and inconsistent entry counts
    if disk_number != 0 || cd_disk != 0 || entries_on_disk != total_entries {
        return Err(MoneyError::Validation(
            "Archivio XLSX multi-disco o incoerente non supportato".to_string(),
        ));
    }

    // Reject ZIP64 sentinel values or suspicious entry counts
    if total_entries == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
        return Err(MoneyError::Validation(
            "Archivio XLSX ZIP64 non supportato per limiti di sicurezza".to_string(),
        ));
    }
    if total_entries > MAX_XLSX_ENTRIES {
        return Err(MoneyError::Validation(format!(
            "Il file XLSX contiene troppi elementi interni ({total_entries}, massimo {MAX_XLSX_ENTRIES})"
        )));
    }
    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| MoneyError::Validation("Offset directory centrale XLSX non valido".to_string()))?;
    if cd_end != eocd_pos {
        return Err(MoneyError::Validation(
            "Directory centrale XLSX non allineata all'EOCD (gap o dati estranei)".to_string(),
        ));
    }

    let mut pos = cd_offset;
    let mut total_uncompressed: u64 = 0;
    for _ in 0..total_entries {
        if pos + 46 > cd_end || &bytes[pos..pos + 4] != CD_SIG {
            return Err(MoneyError::Validation(
                "Intestazione directory centrale XLSX corrotta".to_string(),
            ));
        }
        let comp_size = u32::from_le_bytes([
            bytes[pos + 20],
            bytes[pos + 21],
            bytes[pos + 22],
            bytes[pos + 23],
        ]) as u64;
        let uncomp_size = u32::from_le_bytes([
            bytes[pos + 24],
            bytes[pos + 25],
            bytes[pos + 26],
            bytes[pos + 27],
        ]) as u64;
        if comp_size == 0xFFFF_FFFF || uncomp_size == 0xFFFF_FFFF {
            return Err(MoneyError::Validation(
                "Voce ZIP64 non supportata nell'archivio XLSX".to_string(),
            ));
        }
        total_uncompressed = total_uncompressed
            .checked_add(uncomp_size)
            .ok_or_else(|| MoneyError::Validation("Overflow dimensione decompressa XLSX".to_string()))?;
        if total_uncompressed > MAX_XLSX_UNCOMPRESSED_BYTES {
            return Err(MoneyError::Validation(format!(
                "Il file XLSX supera il limite di sicurezza di {} MiB decompressi",
                MAX_XLSX_UNCOMPRESSED_BYTES / (1024 * 1024)
            )));
        }
        let name_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 30], bytes[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[pos + 32], bytes[pos + 33]]) as usize;
        pos = pos
            .checked_add(46)
            .and_then(|p| p.checked_add(name_len))
            .and_then(|p| p.checked_add(extra_len))
            .and_then(|p| p.checked_add(comment_len))
            .ok_or_else(|| MoneyError::Validation("Overflow metadati XLSX".to_string()))?;
        if pos > cd_end {
            return Err(MoneyError::Validation(
                "Voce directory centrale XLSX troncata".to_string(),
            ));
        }
    }

    if pos != cd_end {
        return Err(MoneyError::Validation(
            "Directory centrale XLSX incoerente (dimensione non corrispondente)".to_string(),
        ));
    }

    Ok(())
}

/// Formats an Excel `Data::Float` without floating-point noise and without destructive
/// `{f:.6}` truncation (`CRITICO-1`).
pub(crate) fn format_float_clean(f: f64) -> String {
    if !f.is_finite() {
        return String::new();
    }
    if f == 0.0 {
        return "0".to_string();
    }
    if f.abs() < 1e15 && (f - f.round()).abs() < 1e-9 {
        let rounded = f.round() as i64;
        return if rounded == 0 {
            "0".to_string()
        } else {
            rounded.to_string()
        };
    }
    // Rust's Display for f64 uses the shortest exact round-trip representation
    // (e.g. 19.99 -> "19.99", 10.0/3.0 -> "3.3333333333333335").
    let formatted = format!("{f}");
    let trimmed = if formatted == "-0" {
        "0".to_string()
    } else {
        formatted
    };

    // Disambiguate non-integer floats shaped like "10.125" (1..=3 non-zero integer digits
    // followed by a single dot and exactly 3 fractional digits) so parse_amount_to_cents
    // always interprets them as decimals rather than Italian thousands separators.
    let unsigned = trimmed.strip_prefix('-').unwrap_or(&trimmed);
    if let Some((int_p, frac_p)) = unsigned.split_once('.') {
        if !frac_p.contains('.')
            && frac_p.len() == 3
            && !int_p.is_empty()
            && int_p != "0"
            && !int_p.starts_with('0')
            && int_p.len() <= 3
            && int_p.bytes().all(|b| b.is_ascii_digit())
            && frac_p.bytes().all(|b| b.is_ascii_digit())
        {
            return format!("{trimmed}0");
        }
    }

    trimmed
}

fn format_datetime_iso(s: &str) -> String {
    let trimmed = s.trim();
    if let Some(prefix) = trimmed.get(..10) {
        if prefix.is_ascii()
            && prefix.as_bytes()[4] == b'-'
            && prefix.as_bytes()[7] == b'-'
        {
            return prefix.to_string();
        }
    }
    trimmed.to_string()
}

fn cell_to_string(cell: &Data) -> (String, bool) {
    match cell {
        Data::Empty => (String::new(), false),
        Data::String(s) => (s.trim().to_string(), false),
        Data::Int(i) => (i.to_string(), false),
        Data::Float(f) => (format_float_clean(*f), false),
        Data::Bool(b) => (if *b { "true" } else { "false" }.to_string(), false),
        Data::DateTime(dt) => {
            if let Some(ndt) = dt.as_datetime() {
                (ndt.format("%Y-%m-%d").to_string(), false)
            } else if let Some(iso) = excel_serial_to_date(dt.as_f64()) {
                (iso, false)
            } else {
                (format_float_clean(dt.as_f64()), false)
            }
        }
        Data::DateTimeIso(s) => (format_datetime_iso(s), false),
        Data::DurationIso(s) => (s.trim().to_string(), false),
        Data::Error(_) => (String::new(), true),
    }
}

fn dataref_to_string(cell: &DataRef<'_>) -> (String, bool) {
    match cell {
        DataRef::Empty => (String::new(), false),
        DataRef::String(s) => (s.trim().to_string(), false),
        DataRef::SharedString(s) => (s.trim().to_string(), false),
        DataRef::Int(i) => (i.to_string(), false),
        DataRef::Float(f) => (format_float_clean(*f), false),
        DataRef::Bool(b) => (if *b { "true" } else { "false" }.to_string(), false),
        DataRef::DateTime(dt) => {
            if let Some(ndt) = dt.as_datetime() {
                (ndt.format("%Y-%m-%d").to_string(), false)
            } else if let Some(iso) = excel_serial_to_date(dt.as_f64()) {
                (iso, false)
            } else {
                (format_float_clean(dt.as_f64()), false)
            }
        }
        DataRef::DateTimeIso(s) => (format_datetime_iso(s), false),
        DataRef::DurationIso(s) => (s.trim().to_string(), false),
        DataRef::Error(_) => (String::new(), true),
    }
}

fn select_sheet_name(sheets: &[String], requested: Option<&str>) -> MoneyResult<Option<String>> {
    match requested.map(str::trim).filter(|s| !s.is_empty()) {
        Some(req) => {
            if sheets.iter().any(|s| s == req) {
                Ok(Some(req.to_string()))
            } else {
                Err(MoneyError::Validation(format!(
                    "Foglio '{req}' non trovato. Fogli disponibili: {}",
                    sheets.join(", ")
                )))
            }
        }
        None => Ok(None),
    }
}

fn read_xlsx_rows_streaming(
    workbook: &mut Xlsx<Cursor<Vec<u8>>>,
    sheet_name: &str,
) -> MoneyResult<(Vec<Vec<String>>, usize)> {
    let mut cell_reader = workbook.worksheet_cells_reader(sheet_name).map_err(|e| {
        MoneyError::Validation(format!("Impossibile leggere il foglio '{sheet_name}': {e}"))
    })?;

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current_row_idx: Option<u32> = None;
    let mut current_row: Vec<String> = Vec::new();
    let mut cell_errors = 0usize;
    let mut total_rows_seen = 0usize;

    let flush_row = |rows: &mut Vec<Vec<String>>,
                     current_row: &mut Vec<String>,
                     total_rows_seen: &mut usize|
     -> MoneyResult<()> {
        *total_rows_seen += 1;
        if *total_rows_seen > MAX_IMPORT_ROWS.saturating_mul(4) {
            return Err(MoneyError::Validation(format!(
                "Il foglio '{sheet_name}' supera il limite massimo di {} righe",
                MAX_IMPORT_ROWS.saturating_mul(4)
            )));
        }
        if current_row.iter().any(|c| !c.is_empty()) {
            if rows.len() >= MAX_IMPORT_ROWS {
                return Err(MoneyError::Validation(format!(
                    "Il foglio '{sheet_name}' supera il limite massimo di {MAX_IMPORT_ROWS} righe dati"
                )));
            }
            rows.push(std::mem::take(current_row));
        } else {
            current_row.clear();
        }
        Ok(())
    };

    while let Some(cell) = cell_reader.next_cell().map_err(|e| {
        MoneyError::Validation(format!("Errore lettura celle foglio '{sheet_name}': {e}"))
    })? {
        let (r, c) = cell.get_position();
        let col_idx = c as usize;
        if col_idx >= MAX_IMPORT_COLS {
            return Err(MoneyError::Validation(format!(
                "Il foglio '{sheet_name}' supera il limite massimo di {MAX_IMPORT_COLS} colonne"
            )));
        }

        if let Some(prev_r) = current_row_idx {
            if r != prev_r {
                flush_row(&mut rows, &mut current_row, &mut total_rows_seen)?;
                current_row_idx = Some(r);
            }
        } else {
            current_row_idx = Some(r);
        }

        if current_row.len() <= col_idx {
            current_row.resize(col_idx + 1, String::new());
        }
        let (val, had_err) = dataref_to_string(cell.get_value());
        if had_err {
            cell_errors += 1;
        }
        current_row[col_idx] = val;
    }

    if current_row_idx.is_some() {
        flush_row(&mut rows, &mut current_row, &mut total_rows_seen)?;
    }

    Ok((rows, cell_errors))
}

fn read_xlsx_from_bytes(
    bytes: Vec<u8>,
    sheet_name: Option<&str>,
) -> MoneyResult<SpreadsheetTable> {
    validate_xlsx_zip_bounds(&bytes)?;

    let mut workbook = Xlsx::new(Cursor::new(bytes)).map_err(|e| {
        MoneyError::Validation(format!("Impossibile aprire il file Excel (XLSX): {e}"))
    })?;

    let sheets = workbook.sheet_names().to_vec();
    if sheets.is_empty() {
        return Err(MoneyError::Validation(
            "Il file Excel non contiene alcun foglio".to_string(),
        ));
    }
    if sheets.len() > MAX_XLSX_SHEETS {
        return Err(MoneyError::Validation(format!(
            "Il file XLSX contiene troppi fogli ({}, massimo {MAX_XLSX_SHEETS})",
            sheets.len()
        )));
    }

    let (selected_sheet, rows, cell_errors) = match select_sheet_name(&sheets, sheet_name)? {
        Some(name) => {
            let (rows, errs) = read_xlsx_rows_streaming(&mut workbook, &name)?;
            (name, rows, errs)
        }
        None => {
            let mut chosen: Option<(String, Vec<Vec<String>>, usize)> = None;
            let mut first_result: Option<(String, Vec<Vec<String>>, usize)> = None;
            for name in &sheets {
                match read_xlsx_rows_streaming(&mut workbook, name) {
                    Ok((rows, errs)) => {
                        if !rows.is_empty() {
                            chosen = Some((name.clone(), rows, errs));
                            break;
                        }
                        if first_result.is_none() {
                            first_result = Some((name.clone(), rows, errs));
                        }
                    }
                    Err(e) => return Err(e),
                }
            }
            chosen
                .or(first_result)
                .unwrap_or_else(|| (sheets[0].clone(), Vec::new(), 0))
        }
    };

    let mut warnings = Vec::new();
    if cell_errors > 0 {
        warnings.push(format!(
            "Rilevate {cell_errors} celle con errore di formula nel foglio '{selected_sheet}', convertite in celle vuote."
        ));
    }

    Ok(SpreadsheetTable {
        format: "xlsx".to_string(),
        sheets,
        selected_sheet,
        rows,
        warnings,
    })
}

fn read_xls_from_bytes(
    bytes: Vec<u8>,
    sheet_name: Option<&str>,
) -> MoneyResult<SpreadsheetTable> {
    let mut options = XlsOptions::default();
    options.max_cells = MAX_XLS_CELLS;

    let mut workbook = Xls::new_with_options(Cursor::new(bytes), options).map_err(|e| {
        MoneyError::Validation(format!("Impossibile aprire il file Excel (XLS): {e}"))
    })?;

    let sheets = workbook.sheet_names().to_vec();
    if sheets.is_empty() {
        return Err(MoneyError::Validation(
            "Il file Excel non contiene alcun foglio".to_string(),
        ));
    }
    if sheets.len() > MAX_XLSX_SHEETS {
        return Err(MoneyError::Validation(format!(
            "Il file XLS contiene troppi fogli ({}, massimo {MAX_XLSX_SHEETS})",
            sheets.len()
        )));
    }

    let selected_sheet = match select_sheet_name(&sheets, sheet_name)? {
        Some(name) => name,
        None => {
            let mut found = None;
            for name in &sheets {
                if let Ok(range) = workbook.worksheet_range(name) {
                    if !range.is_empty()
                        && range.rows().any(|r| {
                            r.iter().any(|c| {
                                let (val, _) = cell_to_string(c);
                                !val.is_empty()
                            })
                        })
                    {
                        found = Some(name.clone());
                        break;
                    }
                }
            }
            found.unwrap_or_else(|| sheets[0].clone())
        }
    };

    let range = workbook.worksheet_range(&selected_sheet).map_err(|e| {
        MoneyError::Validation(format!(
            "Impossibile leggere il foglio '{selected_sheet}': {e}"
        ))
    })?;

    if range.width() > MAX_IMPORT_COLS {
        return Err(MoneyError::Validation(format!(
            "Il foglio '{selected_sheet}' supera il limite massimo di {MAX_IMPORT_COLS} colonne"
        )));
    }
    if range.height() > MAX_IMPORT_ROWS.saturating_mul(4) {
        return Err(MoneyError::Validation(format!(
            "Il foglio '{selected_sheet}' supera il limite massimo di {} righe",
            MAX_IMPORT_ROWS.saturating_mul(4)
        )));
    }

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cell_errors = 0usize;

    for raw_row in range.rows() {
        let mut row: Vec<String> = Vec::with_capacity(raw_row.len());
        for cell in raw_row {
            let (s, had_err) = cell_to_string(cell);
            if had_err {
                cell_errors += 1;
            }
            row.push(s);
        }
        if row.iter().all(|c| c.is_empty()) {
            continue;
        }
        if rows.len() >= MAX_IMPORT_ROWS {
            return Err(MoneyError::Validation(format!(
                "Il foglio '{selected_sheet}' supera il limite massimo di {MAX_IMPORT_ROWS} righe dati"
            )));
        }
        rows.push(row);
    }

    let mut warnings = Vec::new();
    if cell_errors > 0 {
        warnings.push(format!(
            "Rilevate {cell_errors} celle con errore di formula nel foglio '{selected_sheet}', convertite in celle vuote."
        ));
    }

    Ok(SpreadsheetTable {
        format: "xls".to_string(),
        sheets,
        selected_sheet,
        rows,
        warnings,
    })
}

/// Reads an `.xls` or `.xlsx` workbook from bounded bytes (no TOCTOU),
/// pre-validating XLSX ZIP archives and streaming sheets safely.
pub(crate) fn read_spreadsheet_table(
    file_path: &Path,
    sheet_name: Option<&str>,
) -> MoneyResult<SpreadsheetTable> {
    let bytes = crypto::read_regular_file_bounded(file_path, MAX_IMPORT_BYTES)?;

    let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("xls") {
        read_xls_from_bytes(bytes, sheet_name)
    } else {
        read_xlsx_from_bytes(bytes, sheet_name)
    }
}
