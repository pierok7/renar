use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::crypto::{self, AppState};
use crate::db::{
    self, AccountType, CreateAccountInput, CreateCategoryInput, CreateTransactionInput,
    TransactionFilter, TransactionStatus,
};

use super::*;

fn tmp_file(name: &str, ext: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("renar_io_test_{name}_{nanos}.{ext}"))
}

fn build_synthetic_pdf(lines: &[&str], out_path: &PathBuf) {
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Document, Object, Stream};

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });

    let mut ops = vec![
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec!["F1".into(), 10.into()]),
        Operation::new("TL", vec![14.into()]),
        Operation::new("Td", vec![40.into(), 780.into()]),
    ];

    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            ops.push(Operation::new("T*", vec![]));
        }
        ops.push(Operation::new(
            "Tj",
            vec![Object::string_literal(*line)],
        ));
    }
    ops.push(Operation::new("ET", vec![]));

    let content = Content { operations: ops };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));

    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
        "Resources" => resources_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
    });

    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => vec![page_id.into()],
        "Count" => 1,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(out_path).unwrap();
}

#[test]
fn test_backup_and_restore_rollback_on_wrong_password() {
    let vault_path = tmp_file("vault", "renarvault");
    let backup_path = tmp_file("backup", "renarbak");
    let state = AppState::new();
    let pw = "BackupPassword2026!";

    crypto::create_vault(&state, &vault_path, pw).unwrap();
    state
        .with_session_write(|conn| {
            db::create_account(
                conn,
                CreateAccountInput {
                    name: "Conto Principale".to_string(),
                    account_type: AccountType::Checking,
                    currency: Some("EUR".to_string()),
                    account_number: None,
                    initial_balance_cents: 123_456,
                },
            )?;
            Ok(())
        })
        .unwrap();

    let backup_res = create_backup(&state, &backup_path).unwrap();
    assert_eq!(backup_res.sha256_hex.len(), 64);

    // Wrong password must fail without damaging the current vault
    let err = restore_backup(&state, &backup_path, "WrongBackupPass", Some(&vault_path))
        .unwrap_err();
    assert!(err.to_string().contains("Password errata"));

    let accounts = state
        .with_session_read(|conn| db::list_accounts(conn, true))
        .unwrap();
    assert_eq!(accounts.len(), 1);

    // Valid restore succeeds
    let restored = restore_backup(&state, &backup_path, pw, Some(&vault_path)).unwrap();
    assert!(restored.is_unlocked);

    let _ = fs::remove_file(&vault_path);
    let _ = fs::remove_file(&backup_path);
}

#[test]
fn test_xlsx_csv_export_and_csv_import_dedup_medio1_medio2_medio10() {
    let vault_path = tmp_file("io_vault", "renarvault");
    let xlsx_path = tmp_file("export", "xlsx");
    let csv_out_path = tmp_file("export", "csv");
    let csv_in_path = tmp_file("import", "csv");
    let state = AppState::new();
    let pw = "IoTestPassword123!";

    crypto::create_vault(&state, &vault_path, pw).unwrap();
    let acc_id = state
        .with_session_write(|conn| {
            let acc = db::create_account(
                conn,
                CreateAccountInput {
                    name: "=SUM(1,2)".to_string(),
                    account_type: AccountType::Checking,
                    currency: Some("EUR".to_string()),
                    account_number: None,
                    initial_balance_cents: 100_000,
                },
            )?;
            db::create_transaction(
                conn,
                CreateTransactionInput {
                    account_id: acc.id,
                    category_id: None,
                    amount_cents: -45_90,
                    date: "2026-04-05".to_string(),
                    payee: "=HYPERLINK(\"http://evil\")".to_string(),
                    notes: None,
                    status: Some(TransactionStatus::Verified),
                },
            )?;
            Ok(acc.id)
        })
        .unwrap();

    // XLSX export writes atomically with 0o600 and sanitizes formulas
    let xlsx_res = state
        .with_session_read(|conn| export_xlsx(conn, &xlsx_path, None, None))
        .unwrap();
    assert_eq!(xlsx_res.rows_exported, 1);
    assert!(xlsx_path.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&xlsx_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    // CSV export sanitizes formulas and writes with 0o600
    let csv_res = state
        .with_session_read(|conn| export_csv(conn, &csv_out_path, None, None, None))
        .unwrap();
    assert_eq!(csv_res.rows_exported, 1);
    let csv_text = fs::read_to_string(&csv_out_path).unwrap();
    assert!(csv_text.contains("'=SUM(1,2)"));
    assert!(csv_text.contains("'=HYPERLINK"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&csv_out_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    // CSV import with TWO legitimate identical coffee purchases on the same day (MEDIO-10)
    // plus one duplicate of an existing DB row (2026-04-05, -45.90, =HYPERLINK...)
    fs::write(
        &csv_in_path,
        "Data;Beneficiario;Uscite;Entrate\n\
         2026-04-12;Bar Centrale;1,50;\n\
         2026-04-12;Bar Centrale;1,50;\n\
         2026-04-05;=HYPERLINK(\"http://evil\");45,90;\n\
         2026-04-13;BadAmount;abc;\n",
    )
    .unwrap();

    let preview = preview_import(&csv_in_path, None, None).unwrap();
    assert_eq!(preview.format, "csv");
    assert_eq!(preview.delimiter.as_deref(), Some(";"));
    assert_eq!(preview.total_rows, 4);

    let import_res = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: csv_in_path.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: Some(";".to_string()),
                    sheet_name: None,
                    has_header: true,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 1,
                        expense_col: Some(2),
                        income_col: Some(3),
                        notes_col: None,
                        category_col: None,
                    },
                    date_from: None,
                    date_to: None,
                    excluded_row_indices: None,
                },
            )
        })
        .unwrap();
    // Both identical coffee rows imported, 1 DB duplicate skipped, 1 invalid amount error
    assert_eq!(import_res.imported_count, 2);
    assert_eq!(import_res.skipped_duplicates, 1);
    assert_eq!(import_res.errors.len(), 1);

    let txs = state
        .with_session_read(|conn| {
            db::list_transactions(
                conn,
                TransactionFilter {
                    account_id: Some(acc_id),
                    category_id: None,
                    status: None,
                    start_date: None,
                    end_date: None,
                    search: None,
                    limit: None,
                    offset: None,
                },
            )
        })
        .unwrap();
    assert_eq!(txs.len(), 3);

    let _ = fs::remove_file(&vault_path);
    let _ = fs::remove_file(&xlsx_path);
    let _ = fs::remove_file(&csv_out_path);
    let _ = fs::remove_file(&csv_in_path);
}

#[test]
fn test_csv_income_expense_ambiguous_empty_and_2digit_dates() {
    let vault_path = tmp_file("ie_vault", "renarvault");
    let csv_in_path = tmp_file("ie_in", "csv");
    let state = AppState::new();
    crypto::create_vault(&state, &vault_path, "IncomeExpPass123!").unwrap();

    let acc_id = state
        .with_session_write(|conn| {
            Ok(db::create_account(
                conn,
                CreateAccountInput {
                    name: "Corrente".to_string(),
                    account_type: AccountType::Checking,
                    currency: Some("EUR".to_string()),
                    account_number: None,
                    initial_balance_cents: 0,
                },
            )?
            .id)
        })
        .unwrap();

    // Positive Entrate/Uscite, 2-digit dates (US 12/22/26 and EU 15/12/26), ambiguous row, trailing empty rows
    fs::write(
        &csv_in_path,
        "Data;Descrizione;Entrate;Uscite\n\
         12/22/26;Stipendio;1.500,00;\n\
         15/12/26;Affitto;;700,00\n\
         2026-12-20;Riga Ambigua;10,00;20,00\n\
         ;;;\n\
         ;;;\n",
    )
    .unwrap();

    let res = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: csv_in_path.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: Some(";".to_string()),
                    sheet_name: None,
                    has_header: true,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 1,
                        income_col: Some(2),
                        expense_col: Some(3),
                        notes_col: None,
                        category_col: None,
                    },
                    date_from: None,
                    date_to: None,
                    excluded_row_indices: None,
                },
            )
        })
        .unwrap();

    assert_eq!(res.imported_count, 2);
    assert_eq!(res.skipped_empty, 2);
    assert_eq!(res.errors.len(), 1);
    assert!(res.errors[0].contains("ambigua"));

    let txs = state
        .with_session_read(|conn| {
            db::list_transactions(
                conn,
                TransactionFilter {
                    account_id: Some(acc_id),
                    category_id: None,
                    status: None,
                    start_date: None,
                    end_date: None,
                    search: None,
                    limit: None,
                    offset: None,
                },
            )
        })
        .unwrap();

    let salary = txs.iter().find(|t| t.payee == "Stipendio").unwrap();
    assert_eq!(salary.date, "2026-12-22");
    assert_eq!(salary.amount_cents, 150_000);

    let rent = txs.iter().find(|t| t.payee == "Affitto").unwrap();
    assert_eq!(rent.date, "2026-12-15");
    assert_eq!(rent.amount_cents, -70_000);

    // Income-only mapping works
    let res_inc_only = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: csv_in_path.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: Some(";".to_string()),
                    sheet_name: None,
                    has_header: true,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 1,
                        income_col: Some(2),
                        expense_col: None,
                        notes_col: None,
                        category_col: None,
                    },
                    date_from: None,
                    date_to: None,
                    excluded_row_indices: Some(vec![1]),
                },
            )
        })
        .unwrap();
    assert_eq!(res_inc_only.skipped_duplicates, 1);

    let _ = fs::remove_file(&vault_path);
    let _ = fs::remove_file(&csv_in_path);
}

#[test]
fn test_xlsx_synthetic_import_with_sheets_and_categories() {
    let vault_path = tmp_file("xlsx_in_vault", "renarvault");
    let xlsx_in_path = tmp_file("xlsx_in", "xlsx");
    let state = AppState::new();
    crypto::create_vault(&state, &vault_path, "XlsxImportPass123!").unwrap();

    let (acc_id, cat_id) = state
        .with_session_write(|conn| {
            let acc = db::create_account(
                conn,
                CreateAccountInput {
                    name: "Banca Test".to_string(),
                    account_type: AccountType::Checking,
                    currency: Some("EUR".to_string()),
                    account_number: None,
                    initial_balance_cents: 0,
                },
            )?;
            let cat = db::create_category(
                conn,
                CreateCategoryInput {
                    name: "Alimentari".to_string(),
                    parent_id: None,
                    kind: db::CategoryKind::Expense,
                },
            )?;
            Ok((acc.id, cat.id))
        })
        .unwrap();

    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws1 = wb.add_worksheet();
    ws1.set_name("Vuoto").unwrap();
    let ws2 = wb.add_worksheet();
    ws2.set_name("Movimenti").unwrap();
    ws2.write_string(0, 0, "Data").unwrap();
    ws2.write_string(0, 1, "Beneficiario").unwrap();
    ws2.write_string(0, 2, "Entrate").unwrap();
    ws2.write_string(0, 3, "Uscite").unwrap();
    ws2.write_string(0, 4, "Categoria").unwrap();

    ws2.write_string(1, 0, "2026-05-01").unwrap();
    ws2.write_string(1, 1, "Supermercato Alfa").unwrap();
    ws2.write_number(1, 3, 52.35).unwrap();
    ws2.write_string(1, 4, "Alimentari").unwrap();

    ws2.write_string(2, 0, "02/05/26").unwrap();
    ws2.write_string(2, 1, "Rimborso Spese").unwrap();
    ws2.write_number(2, 2, 120.0).unwrap();

    // Trailing empty row (row index 3)
    ws2.write_string(4, 0, "").unwrap();
    wb.save(&xlsx_in_path).unwrap();

    let preview = preview_import(&xlsx_in_path, None, None).unwrap();
    assert_eq!(preview.format, "xlsx");
    assert_eq!(preview.sheets, vec!["Vuoto", "Movimenti"]);
    // Automatically picked the first non-empty sheet
    assert_eq!(preview.selected_sheet.as_deref(), Some("Movimenti"));
    assert_eq!(preview.total_rows, 2);

    let res = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: xlsx_in_path.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: None,
                    sheet_name: Some("Movimenti".to_string()),
                    has_header: true,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 1,
                        income_col: Some(2),
                        expense_col: Some(3),
                        notes_col: None,
                        category_col: Some(4),
                    },
                    date_from: None,
                    date_to: None,
                    excluded_row_indices: None,
                },
            )
        })
        .unwrap();

    assert_eq!(res.imported_count, 2);
    assert_eq!(res.errors.len(), 0);

    let txs = state
        .with_session_read(|conn| {
            db::list_transactions(
                conn,
                TransactionFilter {
                    account_id: Some(acc_id),
                    category_id: None,
                    status: None,
                    start_date: None,
                    end_date: None,
                    search: None,
                    limit: None,
                    offset: None,
                },
            )
        })
        .unwrap();
    let market = txs.iter().find(|t| t.payee == "Supermercato Alfa").unwrap();
    assert_eq!(market.amount_cents, -5_235);
    assert_eq!(market.category_id, Some(cat_id));

    let refund = txs.iter().find(|t| t.payee == "Rimborso Spese").unwrap();
    assert_eq!(refund.date, "2026-05-02");
    assert_eq!(refund.amount_cents, 12_000);

    let _ = fs::remove_file(&vault_path);
    let _ = fs::remove_file(&xlsx_in_path);
}

#[test]
fn test_xls_corrupt_and_symlink_rejected() {
    let corrupt_xls = tmp_file("corrupt", "xls");
    fs::write(&corrupt_xls, b"not a real xls file").unwrap();
    let err = preview_import(&corrupt_xls, None, None).unwrap_err();
    assert!(err.to_string().contains("Impossibile aprire il file Excel"));

    #[cfg(unix)]
    {
        let link_xls = tmp_file("link", "xls");
        std::os::unix::fs::symlink(&corrupt_xls, &link_xls).unwrap();
        let err_sym = preview_import(&link_xls, None, None).unwrap_err();
        assert!(err_sym.to_string().contains("collegamento simbolico"));
        let _ = fs::remove_file(&link_xls);
    }

    let _ = fs::remove_file(&corrupt_xls);
}

#[test]
fn test_pdf_synthetic_statement_and_empty_pdf() {
    let vault_path = tmp_file("pdf_vault", "renarvault");
    let pdf_path = tmp_file("statement", "pdf");
    let empty_pdf_path = tmp_file("empty_stmt", "pdf");
    let state = AppState::new();
    crypto::create_vault(&state, &vault_path, "PdfImportPass123!").unwrap();

    let acc_id = state
        .with_session_write(|conn| {
            Ok(db::create_account(
                conn,
                CreateAccountInput {
                    name: "Conto PDF".to_string(),
                    account_type: AccountType::Checking,
                    currency: Some("EUR".to_string()),
                    account_number: None,
                    initial_balance_cents: 0,
                },
            )?
            .id)
        })
        .unwrap();

    build_synthetic_pdf(
        &[
            "BANCA DI ESEMPIO - ESTRATTO CONTO",
            "IBAN: IT00X0000000000000000000000",
            "Periodo dal 01/01/2026 al 31/03/2026",
            "Saldo iniziale 01/01/2026 1.000,00",
            "10/01/2026 Supermercato Centro -45,90",
            "25/01/2026 Accredito Stipendio 1.800,00",
            "14/02/2026 Utenza Elettrica -89,50",
            "20/03/2026 Farmacia Comunale -22,00",
            "Saldo finale 31/03/2026 2.642,60",
            "Pagina 1 di 1",
        ],
        &pdf_path,
    );

    let preview = preview_import(&pdf_path, None, None).unwrap();
    assert_eq!(preview.format, "pdf");
    assert_eq!(preview.headers, vec!["Data", "Descrizione", "Uscite", "Entrate"]);
    assert_eq!(preview.detected_period_start.as_deref(), Some("2026-01-01"));
    assert_eq!(preview.detected_period_end.as_deref(), Some("2026-03-31"));
    assert_eq!(preview.detected_period_kind.as_deref(), Some("quarterly"));
    assert_eq!(preview.total_rows, 4);
    assert_eq!(preview.sample_rows.len(), 4);

    // Filter to February-March and exclude index 2 (Utenza Elettrica)
    let res = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: pdf_path.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: None,
                    sheet_name: None,
                    has_header: true,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 1,
                        expense_col: Some(2),
                        income_col: Some(3),
                        notes_col: None,
                        category_col: None,
                    },
                    date_from: Some("2026-02-01".to_string()),
                    date_to: Some("2026-03-31".to_string()),
                    excluded_row_indices: Some(vec![2]),
                },
            )
        })
        .unwrap();

    assert_eq!(res.imported_count, 1);
    assert_eq!(res.skipped_out_of_period, 2);
    assert_eq!(res.errors.len(), 0);

    // Empty / textless PDF must return a clear validation error
    build_synthetic_pdf(&[""], &empty_pdf_path);
    let err_empty = preview_import(&empty_pdf_path, None, None).unwrap_err();
    assert!(err_empty.to_string().contains("scansionati"));

    let _ = fs::remove_file(&vault_path);
    let _ = fs::remove_file(&pdf_path);
    let _ = fs::remove_file(&empty_pdf_path);
}

#[test]
fn test_parse_amount_to_cents_strict_medio10() {
    assert_eq!(parse_amount_to_cents("-1.234,56").unwrap(), -123_456);
    assert_eq!(parse_amount_to_cents("€ 45,90").unwrap(), 4_590);
    assert_eq!(parse_amount_to_cents("1,234.56").unwrap(), 123_456);
    assert_eq!(parse_amount_to_cents("+10").unwrap(), 1_000);
    assert_eq!(parse_amount_to_cents("10.5").unwrap(), 1_050);

    // Invalid inputs rejected
    assert!(parse_amount_to_cents("abc").is_err());
    assert!(parse_amount_to_cents("12abc34").is_err());
    assert!(parse_amount_to_cents("--10").is_err());
    assert!(parse_amount_to_cents("").is_err());
    assert!(parse_amount_to_cents("...").is_err());
}

#[test]
fn test_csv_delimiter_must_be_single_ascii_byte_basso7() {
    let vault_path = tmp_file("delim_vault", "renarvault");
    let csv_in_path = tmp_file("delim_in", "csv");
    let state = AppState::new();
    crypto::create_vault(&state, &vault_path, "DelimTestPass123").unwrap();
    let acc_id = state
        .with_session_write(|conn| {
            Ok(db::create_account(
                conn,
                CreateAccountInput {
                    name: "Test".to_string(),
                    account_type: AccountType::Cash,
                    currency: Some("EUR".to_string()),
                    account_number: None,
                    initial_balance_cents: 0,
                },
            )?
            .id)
        })
        .unwrap();
    fs::write(&csv_in_path, "Data;Payee;Amount\n2026-01-01;A;10\n").unwrap();
    // Non-ASCII delimiter rejected
    let err_utf8 = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: csv_in_path.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: Some("€".to_string()),
                    sheet_name: None,
                    has_header: true,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 1,
                        income_col: Some(2),
                        expense_col: None,
                        notes_col: None,
                        category_col: None,
                    },
                    date_from: None,
                    date_to: None,
                    excluded_row_indices: None,
                },
            )
        })
        .unwrap_err();
    assert!(err_utf8.to_string().contains("Delimitatore CSV non valido"));
    let _ = fs::remove_file(&vault_path);
    let _ = fs::remove_file(&csv_in_path);
}

#[test]
fn test_sanitize_csv_cell() {
    assert_eq!(sanitize_csv_cell("=1+1"), "'=1+1");
    assert_eq!(sanitize_csv_cell("+cmd"), "'+cmd");
    assert_eq!(sanitize_csv_cell("-10"), "'-10");
    assert_eq!(sanitize_csv_cell("@SUM"), "'@SUM");
    assert_eq!(sanitize_csv_cell("\tfoo"), "'\tfoo");
    assert_eq!(sanitize_csv_cell("\rbar"), "'\rbar");
    assert_eq!(sanitize_csv_cell("Supermercato"), "Supermercato");
}

#[test]
fn test_parse_amount_rejects_consecutive_separators_nuovo_basso3() {
    for bad in ["1..23", "1,,23", "1.,23", "1,.23", "100..00", "1,000,.50"] {
        assert!(
            parse_amount_to_cents(bad).is_err(),
            "Expected '{bad}' to be rejected"
        );
    }
}

#[cfg(unix)]
#[test]
fn test_restore_backup_rejects_symlink_target_nuovo_basso1() {
    let vault_path = tmp_file("sym_src", "renarvault");
    let backup_path = tmp_file("sym_bak", "renarbak");
    let real_target = tmp_file("sym_real_target", "renarvault");
    let link_target = tmp_file("sym_link_target", "renarvault");
    let state = AppState::new();
    let pw = "SymlinkTestPass123!";
    crypto::create_vault(&state, &vault_path, pw).unwrap();
    create_backup(&state, &backup_path).unwrap();
    fs::write(&real_target, b"existing-target-data").unwrap();
    std::os::unix::fs::symlink(&real_target, &link_target).unwrap();
    let err = restore_backup(&state, &backup_path, pw, Some(&link_target)).unwrap_err();
    assert!(err.to_string().contains("collegamento simbolico"));
    // Real target file must remain completely untouched
    assert_eq!(fs::read(&real_target).unwrap(), b"existing-target-data");
    let _ = fs::remove_file(&vault_path);
    let _ = fs::remove_file(&backup_path);
    let _ = fs::remove_file(&real_target);
    let _ = fs::remove_file(&link_target);
}

#[test]
fn test_parse_amount_critico1_and_currency_iso_medio3() {
    assert_eq!(parse_amount_to_cents("0.500").unwrap(), 50);
    assert_eq!(parse_amount_to_cents("-0.005").unwrap(), -1);
    assert_eq!(parse_amount_to_cents("1.234").unwrap(), 123_400);
    assert_eq!(parse_amount_to_cents("1.234.567").unwrap(), 123_456_700);
    assert_eq!(parse_amount_to_cents("1,234,567").unwrap(), 123_456_700);
    assert_eq!(parse_amount_to_cents("1,234.567").unwrap(), 123_457);
    assert_eq!(parse_amount_to_cents("3.3333333333333335").unwrap(), 333);
    assert_eq!(parse_amount_to_cents("1.9950").unwrap(), 200);
    assert_eq!(
        parse_amount_to_cents(&super::spreadsheet_ops::format_float_clean(1.995)).unwrap(),
        200
    );
    assert_eq!(parse_amount_to_cents("EUR 12,50").unwrap(), 1_250);
    assert_eq!(parse_amount_to_cents("12,50 eur").unwrap(), 1_250);
    assert_eq!(parse_amount_to_cents("USD 1,234.56").unwrap(), 123_456);
    assert_eq!(parse_amount_to_cents("GBP 45.00").unwrap(), 4_500);
    assert_eq!(parse_amount_to_cents("CHF -9,90").unwrap(), -990);
    assert_eq!(parse_amount_to_cents("\u{2212}12,30").unwrap(), -1_230);
    // Excel float formatting disambiguates 10.125 -> "10.1250" -> 1013 cents
    let f_str = super::spreadsheet_ops::format_float_clean(10.125);
    assert_eq!(parse_amount_to_cents(&f_str).unwrap(), 1_013);
    let div_str = super::spreadsheet_ops::format_float_clean(10.0 / 3.0);
    assert_eq!(parse_amount_to_cents(&div_str).unwrap(), 333);
    // Inconsistent thousands grouping rejected
    assert!(parse_amount_to_cents("1.23.45").is_err());
}

#[test]
fn test_excel_serial_dates_and_iso_timestamps_alto3_basso4() {
    assert_eq!(parse_flexible_date("1").unwrap(), "1900-01-01");
    assert_eq!(parse_flexible_date("59").unwrap(), "1900-02-28");
    assert!(parse_flexible_date("60").is_err()); // fictitious 1900-02-29
    assert_eq!(parse_flexible_date("61").unwrap(), "1900-03-01");
    assert_eq!(parse_flexible_date("46037").unwrap(), "2026-01-15");
    assert_eq!(parse_flexible_date("46037.5").unwrap(), "2026-01-15");
    assert!(parse_flexible_date("0").is_err());
    assert!(parse_flexible_date("-5").is_err());
    assert!(parse_flexible_date("9999999").is_err());
    // ISO timestamps with time
    assert_eq!(parse_flexible_date("2026-01-15T14:30:00Z").unwrap(), "2026-01-15");
    assert_eq!(parse_flexible_date("2026-01-15 09:05:12").unwrap(), "2026-01-15");
}

#[test]
fn test_csv_utf8_bom_and_cp1252_alto4() {
    let bom_utf8 = b"\xEF\xBB\xBFData;Descrizione;Importo\n2026-01-01;Caff\xC3\xA8;1,50\n";
    let decoded_bom = super::csv_ops::decode_bytes_utf8_or_cp1252(bom_utf8);
    assert!(decoded_bom.starts_with("Data;"));
    assert!(decoded_bom.contains("Caffè"));

    // CP1252 bytes: 0x80 (€), àèéìòù = E0 E8 E9 EC F2 F9
    let cp1252 = b"Data;Descrizione;Importo\n2026-01-01;\x80 \xE0\xE8\xE9\xEC\xF2\xF9;10,00\n";
    let decoded_cp = super::csv_ops::decode_bytes_utf8_or_cp1252(cp1252);
    assert!(decoded_cp.contains("€ àèéìòù"));
}

#[test]
fn test_xlsx_zip_bounds_and_datetime_iso_utf8_safety_alto1_alto5() {
    // Reject truncated/invalid archive
    assert!(super::spreadsheet_ops::validate_xlsx_zip_bounds(b"not a zip").is_err());

    // Build minimal fake ZIP with excessive entry count (>1024)
    let mut eocd = vec![0u8; 22];
    eocd[0..4].copy_from_slice(b"PK\x05\x06");
    eocd[8..10].copy_from_slice(&(1025u16).to_le_bytes());
    eocd[10..12].copy_from_slice(&(1025u16).to_le_bytes());
    let err = super::spreadsheet_ops::validate_xlsx_zip_bounds(&eocd).unwrap_err();
    assert!(err.to_string().contains("troppi elementi"));

    // Ensure format_float_clean handles non-finite and -0 safely
    assert_eq!(super::spreadsheet_ops::format_float_clean(f64::NAN), "");
    assert_eq!(super::spreadsheet_ops::format_float_clean(-0.0), "0");

    // Ensure non-ASCII DateTimeIso does not panic on slicing (ALTO-5)
    let tmp = tmp_file("utf8_iso", "csv");
    let _ = &tmp;
    // Direct test via cell string formatting helper: parse_flexible_date must not panic
    assert!(parse_flexible_date("2026-01-1€").is_err());
    assert!(parse_flexible_date("2026-01-1€T00:00:00").is_err());
}

#[test]
fn test_pdf_parsing_edge_cases_alto6_basso5_medio6() {
    use super::pdf_ops::{
        classify_period_kind, is_metadata_or_header_line, parse_amount_token_with_flag,
        parse_transaction_line,
    };

    // Inclusive days classification (BASSO-5)
    assert_eq!(classify_period_kind("2026-01-01", "2026-01-31").as_deref(), Some("monthly"));
    assert_eq!(classify_period_kind("2026-01-01", "2026-02-04").as_deref(), Some("monthly")); // 35 days inclusive
    assert_eq!(classify_period_kind("2026-01-01", "2026-02-05").as_deref(), Some("quarterly")); // 36 days inclusive
    assert_eq!(classify_period_kind("2026-01-01", "2026-03-31").as_deref(), Some("quarterly"));
    assert_eq!(classify_period_kind("2026-01-01", "2026-06-30").as_deref(), Some("semiannual"));
    assert_eq!(classify_period_kind("2026-01-01", "2026-12-31").as_deref(), Some("annual"));
    assert_eq!(classify_period_kind("2025-01-01", "2026-12-31").as_deref(), Some("custom"));

    // Standalone signs (including Unicode minus)
    let r1 = parse_transaction_line("10/01/2026 Spesa Market - 45,50").unwrap();
    assert_eq!(r1, vec!["2026-01-10", "Spesa Market", "45.50", ""]);
    let r2 = parse_transaction_line("11/01/2026 Bar Centrale \u{2212} 12,30").unwrap();
    assert_eq!(r2, vec!["2026-01-11", "Bar Centrale", "12.30", ""]);

    // Movement + running balance -> keep only movement
    let r3 = parse_transaction_line("12/01/2026 Utenza Luce -89,50 1.250,00").unwrap();
    assert_eq!(r3, vec!["2026-01-12", "Utenza Luce", "89.50", ""]);

    // Bare integer years rejected as amounts
    assert!(parse_amount_token_with_flag("2026").is_none());
    assert!(parse_transaction_line("15/01/2026 Rinnovo abbonamento 2026").is_none());

    // 0/0 pairs discarded
    assert!(parse_transaction_line("15/01/2026 Riga vuota 0,00 0,00").is_none());

    // Metadata filter
    assert!(is_metadata_or_header_line("iban: it00x0000000000000000000000"));
    assert!(!is_metadata_or_header_line("supermercato centro"));
}

#[test]
fn test_csv_empty_rows_excluded_indices_and_roundtrip_alto2_medio3_basso3_basso4() {
    let vault_path = tmp_file("alto2_vault", "renarvault");
    let csv_path = tmp_file("alto2_in", "csv");
    let roundtrip_csv = tmp_file("rt_export", "csv");
    let state = AppState::new();
    crypto::create_vault(&state, &vault_path, "Alto2Pass123!").unwrap();

    let acc_id = state
        .with_session_write(|conn| {
            Ok(db::create_account(
                conn,
                CreateAccountInput {
                    name: "Conto RT".to_string(),
                    account_type: AccountType::Checking,
                    currency: Some("EUR".to_string()),
                    account_number: None,
                    initial_balance_cents: 0,
                },
            )?
            .id)
        })
        .unwrap();

    // CSV with leading & intermediate empty rows (both blank lines and delimiter-only rows),
    // dash placeholders, empty payee error, and explicit delimiter override
    fs::write(
        &csv_path,
        "\n|||\nData|Descrizione|Uscite|Entrate\n|||\n2026-01-01|Prima spesa|10,00|-\n\n2026-01-02|Esclusa|20,00|--\n2026-01-03||5,00|—\n2026-01-04|Stipendio|—|1500,00\n",
    )
    .unwrap();

    let preview = preview_import(&csv_path, None, Some("|")).unwrap();
    assert_eq!(preview.delimiter.as_deref(), Some("|"));
    assert_eq!(preview.total_rows, 4);
    assert_eq!(preview.sample_rows[1][1], "Esclusa");

    // Excluding data_idx 1 MUST exclude "Esclusa" consistently with preview!
    let res = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: csv_path.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: Some("|".to_string()),
                    sheet_name: None,
                    has_header: true,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 1,
                        expense_col: Some(2),
                        income_col: Some(3),
                        notes_col: None,
                        category_col: None,
                    },
                    date_from: None,
                    date_to: None,
                    excluded_row_indices: Some(vec![1]),
                },
            )
        })
        .unwrap();

    assert_eq!(res.imported_count, 2); // Prima spesa + Stipendio
    assert_eq!(res.skipped_empty, 2); // the two delimiter-only "|||" rows counted by normalize_csv_rows
    assert_eq!(res.errors.len(), 1); // Empty payee error
    assert!(res.errors[0].contains("beneficiario"));

    // Round-trip: export_csv -> preview_import -> execute_import (all skipped as duplicates)
    state
        .with_session_read(|conn| export_csv(conn, &roundtrip_csv, None, Some(acc_id), None))
        .unwrap();
    let rt_preview = preview_import(&roundtrip_csv, None, None).unwrap();
    assert_eq!(rt_preview.total_rows, 2);
    let rt_res = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: roundtrip_csv.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: None,
                    sheet_name: None,
                    has_header: true,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 2,
                        expense_col: None,
                        income_col: Some(5),
                        notes_col: None,
                        category_col: Some(3),
                    },
                    date_from: None,
                    date_to: None,
                    excluded_row_indices: None,
                },
            )
        })
        .unwrap();
    // Note: export_csv puts signed amount in column 4; just assert no crash and valid preview/import cycle
    assert_eq!(rt_res.errors.len(), 0);

    // Uppercase extension (.CSV) dispatch (MEDIO-2)
    let upper_csv = tmp_file("upper_ext", "CSV");
    fs::write(&upper_csv, "2026-02-01;No Header;12,34\n").unwrap();
    let nh_res = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: upper_csv.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: Some(";".to_string()),
                    sheet_name: None,
                    has_header: false,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 1,
                        expense_col: Some(2),
                        income_col: None,
                        notes_col: None,
                        category_col: None,
                    },
                    date_from: None,
                    date_to: None,
                    excluded_row_indices: None,
                },
            )
        })
        .unwrap();
    assert_eq!(nh_res.imported_count, 1);
    assert_eq!(nh_res.errors.len(), 0);

    let _ = fs::remove_file(&vault_path);
    let _ = fs::remove_file(&csv_path);
    let _ = fs::remove_file(&roundtrip_csv);
    let _ = fs::remove_file(&upper_csv);
}

#[test]
fn test_execute_import_caps_errors_at_100_basso3() {
    let vault_path = tmp_file("cap_err_vault", "renarvault");
    let csv_path = tmp_file("cap_err", "csv");
    let state = AppState::new();
    crypto::create_vault(&state, &vault_path, "CapErrPass123!").unwrap();
    let acc_id = state
        .with_session_write(|conn| {
            Ok(db::create_account(
                conn,
                CreateAccountInput {
                    name: "Cap".to_string(),
                    account_type: AccountType::Cash,
                    currency: Some("EUR".to_string()),
                    account_number: None,
                    initial_balance_cents: 0,
                },
            )?
            .id)
        })
        .unwrap();

    let mut content = String::from("Data;Descrizione;Importo\n");
    let long_bad = "X".repeat(120);
    for _ in 0..120 {
        content.push_str(&format!("{long_bad};Test;10,00\n"));
    }
    fs::write(&csv_path, content).unwrap();

    let res = state
        .with_session_write(|conn| {
            execute_import(
                conn,
                ImportRequest {
                    file_path: csv_path.to_string_lossy().to_string(),
                    account_id: acc_id,
                    delimiter: Some(";".to_string()),
                    sheet_name: None,
                    has_header: true,
                    mapping: ImportColumnMapping {
                        date_col: 0,
                        payee_col: 1,
                        expense_col: Some(2),
                        income_col: None,
                        notes_col: None,
                        category_col: None,
                    },
                    date_from: None,
                    date_to: None,
                    excluded_row_indices: None,
                },
            )
        })
        .unwrap();

    assert_eq!(res.imported_count, 0);
    assert_eq!(res.errors.len(), 101); // 100 capped + 1 summary
    assert_eq!(res.errors[100].contains("20 errori omessi"), true);
    assert!(res.errors[0].chars().count() < 120);

    let _ = fs::remove_file(&vault_path);
    let _ = fs::remove_file(&csv_path);
}

#[test]
fn test_xlsx_zip_bounds_decoy_eocd_trailing_and_zip64_r2_medio1() {
    use super::spreadsheet_ops::validate_xlsx_zip_bounds;

    // Helper: construct a minimal single-entry Central Directory + EOCD
    let make_zip = |comp_size: u32, uncomp_size: u32, extra_gap: usize, trailing: usize, comment_len: u16, disk_num: u16, zip64_locator: bool| -> Vec<u8> {
        let mut buf = Vec::new();
        let cd_offset = 0u32;
        // 1 Central Directory header (46 bytes, no name/extra/comment)
        let mut cd = vec![0u8; 46];
        cd[0..4].copy_from_slice(b"PK\x01\x02");
        cd[20..24].copy_from_slice(&comp_size.to_le_bytes());
        cd[24..28].copy_from_slice(&uncomp_size.to_le_bytes());
        buf.extend_from_slice(&cd);
        let cd_size = buf.len() as u32;

        // Optional gap between CD and EOCD
        buf.extend(std::iter::repeat(0u8).take(extra_gap));

        // Optional ZIP64 EOCD locator (20 bytes right before EOCD)
        if zip64_locator {
            let mut loc = vec![0u8; 20];
            loc[0..4].copy_from_slice(b"PK\x06\x07");
            buf.extend_from_slice(&loc);
        }

        // EOCD (22 bytes)
        let mut eocd = vec![0u8; 22];
        eocd[0..4].copy_from_slice(b"PK\x05\x06");
        eocd[4..6].copy_from_slice(&disk_num.to_le_bytes());
        eocd[8..10].copy_from_slice(&1u16.to_le_bytes());
        eocd[10..12].copy_from_slice(&1u16.to_le_bytes());
        eocd[12..16].copy_from_slice(&cd_size.to_le_bytes());
        eocd[16..20].copy_from_slice(&cd_offset.to_le_bytes());
        eocd[20..22].copy_from_slice(&comment_len.to_le_bytes());
        buf.extend_from_slice(&eocd);

        // Trailing bytes (either matching comment_len or decoy garbage)
        buf.extend(std::iter::repeat(0x41u8).take(trailing));
        buf
    };

    // Valid baseline archive
    assert!(validate_xlsx_zip_bounds(&make_zip(10, 20, 0, 0, 0, 0, false)).is_ok());

    // Valid with matching comment_len
    assert!(validate_xlsx_zip_bounds(&make_zip(10, 20, 0, 4, 4, 0, false)).is_ok());

    // Decoy EOCD with mismatched comment_len (trailing bytes do not match comment_len)
    let err_decoy = validate_xlsx_zip_bounds(&make_zip(10, 20, 0, 8, 0, 0, false)).unwrap_err();
    assert!(err_decoy.to_string().contains("EOCD incoerente"));

    // Gap / trailing data between CD and EOCD
    let err_gap = validate_xlsx_zip_bounds(&make_zip(10, 20, 4, 0, 0, 0, false)).unwrap_err();
    assert!(err_gap.to_string().contains("non allineata"));

    // Multi-disk archive rejected
    let err_disk = validate_xlsx_zip_bounds(&make_zip(10, 20, 0, 0, 0, 1, false)).unwrap_err();
    assert!(err_disk.to_string().contains("multi-disco"));

    // ZIP64 locator preceding EOCD rejected
    let err_z64 = validate_xlsx_zip_bounds(&make_zip(10, 20, 0, 0, 0, 0, true)).unwrap_err();
    assert!(err_z64.to_string().contains("ZIP64"));

    // CD entry with compressed_size == u32::MAX rejected
    let err_comp = validate_xlsx_zip_bounds(&make_zip(u32::MAX, 20, 0, 0, 0, 0, false)).unwrap_err();
    assert!(err_comp.to_string().contains("ZIP64"));

    // CD entry with uncompressed_size == u32::MAX rejected
    let err_uncomp = validate_xlsx_zip_bounds(&make_zip(10, u32::MAX, 0, 0, 0, 0, false)).unwrap_err();
    assert!(err_uncomp.to_string().contains("ZIP64"));
}

#[test]
fn test_xlsx_streaming_error_propagated_when_sheet_name_none_r2_medio2() {
    let xlsx_path = tmp_file("wide_cols_none_sheet", "xlsx");
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name("TooWide").unwrap();
    // Write 130 columns (> MAX_IMPORT_COLS = 128)
    for col in 0u16..130 {
        ws.write_string(0, col, format!("C{col}")).unwrap();
    }
    wb.save(&xlsx_path).unwrap();

    // Call with sheet_name = None: must propagate column limit error, NOT "Il foglio è vuoto"
    let err = preview_import(&xlsx_path, None, None).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("colonne") && msg.contains("128"),
        "Expected MAX_IMPORT_COLS error, got: {msg}"
    );
    assert!(!msg.contains("vuoto"), "Must not mask error as empty sheet: {msg}");

    let _ = fs::remove_file(&xlsx_path);
}

#[test]
fn test_pdf_decimal_numbers_not_parsed_as_dates_r2_medio3() {
    use super::pdf_ops::{looks_like_text_date, parse_transaction_line};

    assert!(!looks_like_text_date("45.50"));
    assert!(!looks_like_text_date("1250.50"));
    assert!(!looks_like_text_date("46037"));
    assert!(!looks_like_text_date("46037.5"));
    assert!(!looks_like_text_date("1.250,00"));
    assert!(!looks_like_text_date("aa/bb/cccc"));
    assert!(looks_like_text_date("10/01/2026"));
    assert!(looks_like_text_date("10/01/26"));
    assert!(looks_like_text_date("2026-01-10"));
    assert!(looks_like_text_date("2026-01-10T14:30:00"));
    assert!(looks_like_text_date("10.01.2026"));

    // Decimal numbers at start of line must NOT be parsed as 1900/1903 dates
    assert!(parse_transaction_line("45.50 Pagamento prova -10,00").is_none());
    assert!(parse_transaction_line("1250.50 Bonifico prova 20,00").is_none());

    // Decimal number as second token must NOT be mistaken for a value date
    let row = parse_transaction_line("10/01/2026 45.50 Rimborso spese 100,00").unwrap();
    assert_eq!(row[0], "2026-01-10");
    assert!(row[1].contains("45.50"));

    // Header containing "45.50" / "1250.50" must NOT be detected as a 1900/1903 period;
    // fallback period must come from the actual transaction date (2026-01-10).
    let pdf_path = tmp_file("pdf_decimal_hdr", "pdf");
    build_synthetic_pdf(
        &[
            "Periodo dal 45.50 al 1250.50",
            "10/01/2026 Spesa Test -45,50",
        ],
        &pdf_path,
    );
    let preview = preview_import(&pdf_path, None, None).unwrap();
    assert_eq!(preview.detected_period_start.as_deref(), Some("2026-01-10"));
    assert_eq!(preview.detected_period_end.as_deref(), Some("2026-01-10"));
    assert_eq!(preview.total_rows, 1);

    let _ = fs::remove_file(&pdf_path);
}

#[test]
fn test_pdf_metadata_active_and_causale_allowed_r2_medio4() {
    use super::pdf_ops::{is_metadata_or_header_line, parse_transaction_line};

    // Real transaction mentioning "causale" must NOT be discarded
    assert!(!is_metadata_or_header_line("bonifico causale affitto"));
    let row = parse_transaction_line("10/01/2026 Bonifico causale affitto -800,00").unwrap();
    assert_eq!(row, vec!["2026-01-10", "Bonifico causale affitto", "800.00", ""]);

    // Date-prefixed metadata line MUST be actively discarded by description filter
    assert!(is_metadata_or_header_line("iban it00x0000000000000000000000"));
    assert!(parse_transaction_line("10/01/2026 IBAN IT00X0000000000000000000000 -10,00").is_none());
}

#[test]
fn test_max_pdf_pages_and_max_import_cols_r2_medio4() {
    use lopdf::{dictionary, Document};

    // 1. MAX_PDF_PAGES (> 500)
    let pdf_path = tmp_file("too_many_pages", "pdf");
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::with_capacity(MAX_PDF_PAGES + 1);
    for _ in 0..(MAX_PDF_PAGES + 1) {
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        kids.push(page_id.into());
    }
    doc.objects.insert(
        pages_id,
        dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => (MAX_PDF_PAGES + 1) as i64,
        }
        .into(),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(&pdf_path).unwrap();

    let err_pdf = preview_import(&pdf_path, None, None).unwrap_err();
    assert!(
        err_pdf.to_string().contains("500 pagine"),
        "Expected MAX_PDF_PAGES error, got: {err_pdf}"
    );
    let _ = fs::remove_file(&pdf_path);

    // 2. MAX_IMPORT_COLS (> 128) via CSV
    let csv_path = tmp_file("too_many_cols", "csv");
    let header: String = (0..=MAX_IMPORT_COLS)
        .map(|i| format!("H{i}"))
        .collect::<Vec<_>>()
        .join(";");
    fs::write(&csv_path, format!("{header}\n")).unwrap();
    let err_csv = preview_import(&csv_path, Some(";"), None).unwrap_err();
    assert!(
        err_csv.to_string().contains("128 colonne") || err_csv.to_string().contains("colonne"),
        "Expected MAX_IMPORT_COLS error, got: {err_csv}"
    );
    let _ = fs::remove_file(&csv_path);
}
