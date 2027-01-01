use std::path::Path;

use chrono::NaiveDate;
use lopdf::{Document, LoadOptions};

use crate::crypto;
use crate::error::{MoneyError, MoneyResult};

use super::csv_ops::{parse_amount_to_cents, parse_flexible_date};
use super::{MAX_IMPORT_BYTES, MAX_IMPORT_ROWS, MAX_PDF_PAGES};

pub(crate) const MAX_PDF_TEXT_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const MAX_PDF_PAGE_TEXT_BYTES: usize = 4 * 1024 * 1024;
pub(crate) const MAX_PDF_DECOMPRESSED_STREAM_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const MAX_PDF_DESCRIPTION_CHARS: usize = 512;

pub(crate) struct PdfTable {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub detected_period_start: Option<String>,
    pub detected_period_end: Option<String>,
    pub detected_period_kind: Option<String>,
    pub warnings: Vec<String>,
}

/// Classifies a period duration into a canonical statement kind using **inclusive days**
/// (`days = (end - start).num_days() + 1`, `BASSO-5`).
pub(crate) fn classify_period_kind(start_iso: &str, end_iso: &str) -> Option<String> {
    let start = NaiveDate::parse_from_str(start_iso, "%Y-%m-%d").ok()?;
    let end = NaiveDate::parse_from_str(end_iso, "%Y-%m-%d").ok()?;
    let raw_diff = (end - start).num_days();
    if raw_diff < 0 {
        return None;
    }
    let days = raw_diff + 1;
    let kind = match days {
        1..=35 => "monthly",
        36..=105 => "quarterly",
        106..=200 => "semiannual",
        201..=375 => "annual",
        _ => "custom",
    };
    Some(kind.to_string())
}

fn is_balance_or_summary_line(lower: &str) -> bool {
    const SUMMARY_KEYWORDS: &[&str] = &[
        "saldo iniziale",
        "saldo finale",
        "saldo contabile",
        "saldo disponibile",
        "saldo precedente",
        "saldo al",
        "saldo apertura",
        "saldo chiusura",
        "totale movimenti",
        "totale entrate",
        "totale uscite",
        "totale dare",
        "totale avere",
        "riporto",
        "a riportare",
        "riepilogo",
    ];
    if SUMMARY_KEYWORDS.iter().any(|kw| lower.contains(kw)) {
        return true;
    }
    let trimmed = lower.trim();
    trimmed.starts_with("totale ") || trimmed == "totale" || trimmed.starts_with("totali ")
}

fn is_page_footer_line(lower: &str) -> bool {
    let t = lower.trim();
    if t.starts_with("pagina ") || t.starts_with("page ") || t.starts_with("pag. ") {
        if t.contains(" di ") || t.contains(" of ") || t.contains('/') {
            return true;
        }
        if t.split_whitespace().count() <= 2 {
            return true;
        }
    }
    false
}

pub(crate) fn is_metadata_or_header_line(lower: &str) -> bool {
    const META_KEYWORDS: &[&str] = &[
        "iban",
        "bic",
        "swift",
        "intestatario",
        "estratto conto",
        "codice fiscale",
        "partita iva",
        "data contabile",
        "data valuta",
        "descrizione movimenti",
        "filiale",
        "numero conto",
    ];
    META_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

/// Returns true only when `tok` has at least two matching date separators (`/`, `-`, or `.`)
/// and strictly numeric date components, rejecting decimal numbers like `"45.50"` or `"1250.50"`
/// that `parse_flexible_date` would otherwise interpret as Excel 1900-epoch serials (`R2-MEDIO-3`).
pub(crate) fn looks_like_text_date(tok: &str) -> bool {
    if tok.len() < 6 {
        return false;
    }
    for sep in ['/', '-', '.'] {
        if tok.matches(sep).count() == 2 {
            let parts: Vec<&str> = tok.split(sep).collect();
            if parts.len() == 3 && parts.iter().all(|p| !p.is_empty()) {
                let first_ok = parts[0].bytes().all(|b| b.is_ascii_digit());
                let mid_ok = parts[1].bytes().all(|b| b.is_ascii_digit());
                let last_part = if sep == '-' {
                    parts[2].split(['T', ' ']).next().unwrap_or("")
                } else {
                    parts[2]
                };
                let last_ok = !last_part.is_empty() && last_part.bytes().all(|b| b.is_ascii_digit());
                if first_ok && mid_ok && last_ok {
                    return true;
                }
            }
        }
    }
    false
}

fn clean_token_for_date(tok: &str) -> &str {
    tok.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '(' | ')' | '[' | ']'))
}

fn has_monetary_format(raw: &str, had_currency_or_flag: bool) -> bool {
    if had_currency_or_flag {
        return true;
    }
    if raw.contains('€') || raw.contains('$') || raw.contains('£') {
        return true;
    }
    // Accept numbers with explicit decimal fraction (e.g. "45,90", "1.234,56", "12.50", "10,5")
    // or thousands-grouped amounts like "1.234.567" while rejecting bare integers like "2026".
    let last_dot = raw.rfind('.');
    let last_comma = raw.rfind(',');
    match (last_dot, last_comma) {
        (Some(d), Some(c)) => {
            let sep = d.max(c);
            let frac = &raw[sep + 1..];
            matches!(frac.len(), 1 | 2)
        }
        (Some(sep), None) | (None, Some(sep)) => {
            let after = &raw[sep + 1..];
            let sep_ch = if last_dot.is_some() { '.' } else { ',' };
            let count = raw.matches(sep_ch).count();
            matches!(after.len(), 1 | 2) || count >= 2
        }
        (None, None) => false,
    }
}

fn is_standalone_sign(tok: &str) -> Option<char> {
    match tok.trim_matches('\u{00A0}') {
        "-" | "\u{2212}" => Some('-'),
        "+" => Some('+'),
        _ => None,
    }
}

pub(crate) fn parse_amount_token_with_flag(raw: &str) -> Option<(i64, String, Option<char>)> {
    let mut s = raw.trim().replace('\u{00A0}', "");
    if s.is_empty() {
        return None;
    }
    let mut had_marker = false;
    let mut flag = None;

    for cur in ["EUR", "USD", "GBP", "CHF"] {
        if let Some(stripped) = s
            .strip_suffix(cur)
            .or_else(|| s.strip_suffix(&cur.to_ascii_lowercase()))
        {
            s = stripped.trim().to_string();
            had_marker = true;
        }
        if let Some(stripped) = s
            .strip_prefix(cur)
            .or_else(|| s.strip_prefix(&cur.to_ascii_lowercase()))
        {
            s = stripped.trim().to_string();
            had_marker = true;
        }
    }

    if s.len() > 1 {
        if let Some(rest) = s.strip_suffix('D').or_else(|| s.strip_suffix('d')) {
            if rest.chars().last().is_some_and(|c| c.is_ascii_digit()) {
                flag = Some('D');
                had_marker = true;
                s = rest.trim().to_string();
            }
        } else if let Some(rest) = s.strip_suffix('A').or_else(|| s.strip_suffix('a')) {
            if rest.chars().last().is_some_and(|c| c.is_ascii_digit()) {
                flag = Some('A');
                had_marker = true;
                s = rest.trim().to_string();
            }
        }
    }

    if s.contains('€') || s.contains('$') || s.contains('£') {
        had_marker = true;
    }

    let cleaned = s.trim_matches(|c: char| matches!(c, '€' | '$' | '£' | ' ' | '\u{00A0}'));
    if cleaned.is_empty() || !cleaned.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }

    // ALTO-6: require real monetary formatting (decimals, currency symbol/ISO, or D/A flag)
    // so bare integer years like "2026" are never misclassified as amounts.
    if !has_monetary_format(cleaned, had_marker) {
        return None;
    }

    let cents = parse_amount_to_cents(cleaned).ok()?;
    Some((cents, cleaned.to_string(), flag))
}

fn format_abs_cents_plain(cents: i64) -> String {
    let abs = cents.unsigned_abs();
    format!("{}.{:02}", abs / 100, abs % 100)
}

fn month_name_to_num(lower: &str) -> Option<u32> {
    match lower {
        "gennaio" | "january" => Some(1),
        "febbraio" | "february" => Some(2),
        "marzo" | "march" => Some(3),
        "aprile" | "april" => Some(4),
        "maggio" | "may" => Some(5),
        "giugno" | "june" => Some(6),
        "luglio" | "july" => Some(7),
        "agosto" | "august" => Some(8),
        "settembre" | "september" => Some(9),
        "ottobre" | "october" => Some(10),
        "novembre" | "november" => Some(11),
        "dicembre" | "december" => Some(12),
        _ => None,
    }
}

fn last_day_of_month(year: i32, month: u32) -> Option<NaiveDate> {
    let (next_y, next_m) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_y, next_m, 1)?.pred_opt()
}

fn detect_period_from_header(text: &str) -> Option<(String, String)> {
    for line in text.lines() {
        let lower = line.to_lowercase();
        let tokens: Vec<&str> = line.split_whitespace().collect();

        // 1. Two explicit dates on a line (e.g. "dal 01/01/2026 al 31/03/2026" or "Periodo: ...")
        let mut dates: Vec<String> = Vec::new();
        for tok in &tokens {
            let candidate = clean_token_for_date(tok);
            if looks_like_text_date(candidate) {
                if let Ok(iso) = parse_flexible_date(candidate) {
                    dates.push(iso);
                }
            }
        }
        if dates.len() >= 2
            && (lower.contains("dal")
                || lower.contains("periodo")
                || lower.contains("from")
                || lower.contains("estratto")
                || lower.contains(" al "))
        {
            if dates[0] <= dates[1] {
                return Some((dates[0].clone(), dates[1].clone()));
            }
        }

        // 2. Named month + year (e.g. "Marzo 2026")
        if lower.contains("periodo") || lower.contains("estratto") || lower.contains("mese") {
            for win in tokens.windows(2) {
                if let Some(m) = month_name_to_num(
                    &win[0]
                        .to_lowercase()
                        .trim_matches(|c: char| !c.is_alphabetic()),
                ) {
                    if let Ok(y) = win[1]
                        .trim_matches(|c: char| !c.is_ascii_digit())
                        .parse::<i32>()
                    {
                        if (1970..=2100).contains(&y) {
                            if let (Some(s), Some(e)) =
                                (NaiveDate::from_ymd_opt(y, m, 1), last_day_of_month(y, m))
                            {
                                return Some((
                                    s.format("%Y-%m-%d").to_string(),
                                    e.format("%Y-%m-%d").to_string(),
                                ));
                            }
                        }
                    }
                }
            }
        }

        // 3. Explicit year (e.g. "Anno 2026")
        if lower.contains("anno") {
            for win in tokens.windows(2) {
                if win[0].to_lowercase().contains("anno") {
                    if let Ok(y) = win[1]
                        .trim_matches(|c: char| !c.is_ascii_digit())
                        .parse::<i32>()
                    {
                        if (1970..=2100).contains(&y) {
                            return Some((format!("{y}-01-01"), format!("{y}-12-31")));
                        }
                    }
                }
            }
        }
    }
    None
}

fn is_currency_or_dc_word(s: &str) -> Option<&'static str> {
    match s.to_ascii_uppercase().as_str() {
        "EUR" | "USD" | "GBP" | "CHF" | "€" | "$" | "£" => Some("CUR"),
        "D" | "DARE" => Some("D"),
        "A" | "AVERE" => Some("A"),
        _ => None,
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        s.chars().take(max_chars).collect()
    }
}

/// Parses a single text line into canonical `[Data, Descrizione, Uscite, Entrate]`.
pub(crate) fn parse_transaction_line(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if is_page_footer_line(&lower) || is_balance_or_summary_line(&lower) {
        return None;
    }

    let tokens: Vec<&str> = trimmed
        .split(|c: char| c.is_whitespace() || c == '\u{00A0}')
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.len() < 3 {
        return None;
    }

    // First token must be a recognizable text date (rejects bare numbers/decimals and headers).
    let date_cand = clean_token_for_date(tokens[0]);
    if !looks_like_text_date(date_cand) {
        return None;
    }
    let date_iso = parse_flexible_date(date_cand).ok()?;

    // Optional second date (e.g. value date right after booking date)
    let mut desc_start = 1;
    if tokens.len() >= 4 {
        let second = clean_token_for_date(tokens[1]);
        if looks_like_text_date(second) && parse_flexible_date(second).is_ok() {
            desc_start = 2;
        }
    }

    // Consume trailing amount(s) and optional currency / DARE-AVERE / standalone sign tokens
    let mut end = tokens.len();
    let mut trailing_dc: Option<char> = None;
    let mut amounts: Vec<(i64, Option<char>)> = Vec::new();

    while end > desc_start && amounts.len() < 2 {
        let tok = tokens[end - 1];
        if let Some(kind) = is_currency_or_dc_word(tok) {
            if kind == "D" {
                trailing_dc = Some('D');
            } else if kind == "A" {
                trailing_dc = Some('A');
            }
            end -= 1;
            continue;
        }
        if let Some((mut cents, _raw, flag)) = parse_amount_token_with_flag(tok) {
            let eff_flag = flag.or(trailing_dc.take());
            end -= 1;

            // Skip currency symbol immediately preceding an amount
            if end > desc_start && matches!(is_currency_or_dc_word(tokens[end - 1]), Some("CUR")) {
                end -= 1;
            }
            // ALTO-6: absorb standalone sign ('-', '−', '+') right before the amount
            if end > desc_start {
                if let Some(sign) = is_standalone_sign(tokens[end - 1]) {
                    if sign == '-' && cents > 0 {
                        cents = cents.saturating_neg();
                    }
                    end -= 1;
                    // Also skip currency symbol before the sign (e.g. "€ - 45,50")
                    if end > desc_start
                        && matches!(is_currency_or_dc_word(tokens[end - 1]), Some("CUR"))
                    {
                        end -= 1;
                    }
                }
            }
            amounts.push((cents, eff_flag));
        } else {
            break;
        }
    }

    if amounts.is_empty() || end <= desc_start {
        return None;
    }

    // Reverse because we popped from right to left
    amounts.reverse();

    let raw_desc = tokens[desc_start..end].join(" ");
    let description = truncate_chars(raw_desc.trim(), MAX_PDF_DESCRIPTION_CHARS);
    if description.is_empty() {
        return None;
    }
    let desc_lower = description.to_lowercase();
    if is_balance_or_summary_line(&desc_lower) || is_metadata_or_header_line(&desc_lower) {
        return None;
    }

    let (expense_str, income_str) = match amounts.len() {
        2 => {
            let (first_cents, f1) = amounts[0];
            let (second_cents, _f2) = amounts[1];

            // Discard 0/0 pairs
            if first_cents == 0 && second_cents == 0 {
                return None;
            }

            // If BOTH amounts are non-zero, treat the trailing amount as running balance
            // (`importo + saldo progressivo`) and keep only the movement amount (`ALTO-6`).
            if first_cents != 0 && second_cents != 0 {
                match f1 {
                    Some('D') => (format_abs_cents_plain(first_cents), String::new()),
                    Some('A') => (String::new(), format_abs_cents_plain(first_cents)),
                    _ if first_cents < 0 => (format_abs_cents_plain(first_cents), String::new()),
                    _ => (String::new(), format_abs_cents_plain(first_cents)),
                }
            } else {
                // Classic dual-column Uscite | Entrate where one column is zero
                let exp = if first_cents != 0 {
                    format_abs_cents_plain(first_cents)
                } else {
                    String::new()
                };
                let inc = if second_cents != 0 {
                    format_abs_cents_plain(second_cents)
                } else {
                    String::new()
                };
                (exp, inc)
            }
        }
        _ => {
            let (cents, flag) = amounts[0];
            if cents == 0 {
                return None;
            }
            match flag {
                Some('D') => (format_abs_cents_plain(cents), String::new()),
                Some('A') => (String::new(), format_abs_cents_plain(cents)),
                _ if cents < 0 => (format_abs_cents_plain(cents), String::new()),
                _ => (String::new(), format_abs_cents_plain(cents)),
            }
        }
    };

    Some(vec![date_iso, description, expense_str, income_str])
}

/// Extracts text from a PDF document via `lopdf` using bounded memory loading (`MEDIO-1`, `MEDIO-2`),
/// detects statement period, discards headers/footers/balances/metadata, and normalizes
/// transaction rows into canonical `["Data", "Descrizione", "Uscite", "Entrate"]`.
pub(crate) fn read_pdf_table(file_path: &Path) -> MoneyResult<PdfTable> {
    let bytes = crypto::read_regular_file_bounded(file_path, MAX_IMPORT_BYTES)?;

    let options = LoadOptions::with_max_decompressed_size(MAX_PDF_DECOMPRESSED_STREAM_BYTES);
    let doc = Document::load_mem_with_options(&bytes, options).map_err(|e| {
        MoneyError::Validation(format!("Impossibile leggere il file PDF: {e}"))
    })?;

    let pages = doc.get_pages();
    if pages.len() > MAX_PDF_PAGES {
        return Err(MoneyError::Validation(format!(
            "Il file PDF supera il limite massimo di {MAX_PDF_PAGES} pagine"
        )));
    }

    let mut page_numbers: Vec<u32> = pages.keys().copied().collect();
    page_numbers.sort_unstable();

    let mut full_text = String::new();
    let mut warnings = Vec::new();
    for pnum in page_numbers {
        match doc.extract_text_with_limit(&[pnum], MAX_PDF_DECOMPRESSED_STREAM_BYTES) {
            Ok(txt) => {
                if txt.len() > MAX_PDF_PAGE_TEXT_BYTES {
                    return Err(MoneyError::Validation(format!(
                        "La pagina {pnum} del PDF supera il limite massimo di testo ({} MiB)",
                        MAX_PDF_PAGE_TEXT_BYTES / (1024 * 1024)
                    )));
                }
                if !txt.trim().is_empty() {
                    if full_text.len().saturating_add(txt.len()).saturating_add(1)
                        > MAX_PDF_TEXT_BYTES
                    {
                        return Err(MoneyError::Validation(format!(
                            "Il testo estratto dal PDF supera il limite massimo cumulativo di {} MiB",
                            MAX_PDF_TEXT_BYTES / (1024 * 1024)
                        )));
                    }
                    full_text.push_str(&txt);
                    full_text.push('\n');
                }
            }
            Err(e) => {
                warnings.push(format!("Avviso estrazione testo pagina {pnum}: {e}"));
            }
        }
    }

    if full_text.trim().is_empty() {
        return Err(MoneyError::Validation(
            "Il PDF non contiene testo estraibile. I PDF scansionati o basati su immagini non sono supportati offline: esporta un PDF testuale, CSV o Excel."
                .to_string(),
        ));
    }

    let header_period = detect_period_from_header(&full_text);

    let mut rows: Vec<Vec<String>> = Vec::new();
    for line in full_text.lines() {
        if let Some(row) = parse_transaction_line(line) {
            if rows.len() >= MAX_IMPORT_ROWS {
                return Err(MoneyError::Validation(format!(
                    "Il file PDF supera il limite massimo di {MAX_IMPORT_ROWS} movimenti"
                )));
            }
            rows.push(row);
        }
    }

    if rows.is_empty() {
        warnings.push(
            "Nessuna riga di movimento riconosciuta automaticamente nel testo del PDF.".to_string(),
        );
    }

    let (detected_period_start, detected_period_end) = match header_period {
        Some((s, e)) => (Some(s), Some(e)),
        None => {
            let mut min_d: Option<String> = None;
            let mut max_d: Option<String> = None;
            for r in &rows {
                if let Some(d) = r.first() {
                    if min_d.as_ref().is_none_or(|m| d < m) {
                        min_d = Some(d.clone());
                    }
                    if max_d.as_ref().is_none_or(|m| d > m) {
                        max_d = Some(d.clone());
                    }
                }
            }
            (min_d, max_d)
        }
    };

    let detected_period_kind = match (
        detected_period_start.as_deref(),
        detected_period_end.as_deref(),
    ) {
        (Some(s), Some(e)) => classify_period_kind(s, e),
        _ => None,
    };

    let headers = vec![
        "Data".to_string(),
        "Descrizione".to_string(),
        "Uscite".to_string(),
        "Entrate".to_string(),
    ];

    Ok(PdfTable {
        headers,
        rows,
        detected_period_start,
        detected_period_end,
        detected_period_kind,
        warnings,
    })
}
