use chrono::NaiveDate;
use rusqlite::Connection;

use super::*;

fn setup_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    configure_connection(&conn).unwrap();
    init_schema(&conn).unwrap();
    seed_default_categories(&conn).unwrap();
    conn
}

#[test]
fn test_seed_categories_and_atomic_transfer_invariants() {
    let mut conn = setup_db();
    let cats = list_categories(&conn).unwrap();
    assert_eq!(cats.len(), 13);

    let checking = create_account(
        &conn,
        CreateAccountInput {
            name: "Conto Corrente".to_string(),
            account_type: AccountType::Checking,
            currency: Some("EUR".to_string()),
            account_number: Some("IT60X0542811101000000123456".to_string()),
            initial_balance_cents: 100_000,
        },
    )
    .unwrap();
    let savings = create_account(
        &conn,
        CreateAccountInput {
            name: "Conto Deposito".to_string(),
            account_type: AccountType::Savings,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 50_000,
        },
    )
    .unwrap();

    let tr = create_transfer(
        &mut conn,
        CreateTransferInput {
            from_account_id: checking.id,
            to_account_id: savings.id,
            category_id: None,
            amount_cents: 20_000,
            date: "2026-04-10".to_string(),
            payee: "Giroconto mensile".to_string(),
            notes: None,
            status: Some(TransactionStatus::Verified),
        },
    )
    .unwrap();
    assert_eq!(tr.outgoing.amount_cents, -20_000);
    assert_eq!(tr.incoming.amount_cents, 20_000);
    assert_eq!(tr.outgoing.transfer_peer_id, Some(tr.incoming.id));
    assert_eq!(tr.incoming.transfer_peer_id, Some(tr.outgoing.id));

    // Transfer must NOT pollute cashflow or category expenses
    let cf = get_monthly_cashflow(&conn, Some(12), Some("EUR".to_string())).unwrap();
    assert!(cf.iter().all(|p| p.income_cents == 0 && p.expense_cents == 0));

    let cat_exp =
        get_expenses_by_category(&conn, "2026-04-01", "2026-04-30", Some("EUR".to_string()))
            .unwrap();
    assert!(cat_exp.is_empty());

    // Delete one leg deletes both
    delete_transaction(&mut conn, tr.outgoing.id).unwrap();
    let remaining = list_transactions(
        &conn,
        TransactionFilter {
            account_id: None,
            category_id: None,
            status: None,
            start_date: None,
            end_date: None,
            search: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert!(remaining.is_empty());
}

#[test]
fn test_multicurrency_segregation_alto1() {
    let conn = setup_db();
    let eur = create_account(
        &conn,
        CreateAccountInput {
            name: "EUR Main".to_string(),
            account_type: AccountType::Checking,
            currency: Some("eur".to_string()),
            account_number: None,
            initial_balance_cents: 10_000,
        },
    )
    .unwrap();
    let usd = create_account(
        &conn,
        CreateAccountInput {
            name: "USD Wallet".to_string(),
            account_type: AccountType::Checking,
            currency: Some("USD".to_string()),
            account_number: None,
            initial_balance_cents: 5_000,
        },
    )
    .unwrap();

    let food_cat = list_categories(&conn)
        .unwrap()
        .into_iter()
        .find(|c| c.name == "Spesa Alimentare")
        .unwrap();

    create_transaction(
        &conn,
        CreateTransactionInput {
            account_id: eur.id,
            category_id: Some(food_cat.id),
            amount_cents: -2_000,
            date: "2026-05-10".to_string(),
            payee: "Supermercato EUR".to_string(),
            notes: None,
            status: Some(TransactionStatus::Reconciled),
        },
    )
    .unwrap();
    create_transaction(
        &conn,
        CreateTransactionInput {
            account_id: usd.id,
            category_id: Some(food_cat.id),
            amount_cents: -1_500,
            date: "2026-05-10".to_string(),
            payee: "Grocery USD".to_string(),
            notes: None,
            status: Some(TransactionStatus::Verified),
        },
    )
    .unwrap();

    // Accounts summary (single LEFT JOIN query) returns separate totals per currency
    let summary = get_accounts_summary(&conn).unwrap();
    assert_eq!(summary.accounts.len(), 2);
    assert_eq!(
        summary.totals_by_currency,
        vec![
            CurrencyTotal {
                currency: "EUR".to_string(),
                total_balance_cents: 8_000,
                account_count: 1,
            },
            CurrencyTotal {
                currency: "USD".to_string(),
                total_balance_cents: 3_500,
                account_count: 1,
            },
        ]
    );

    // Expenses by category strictly filtered by currency
    let eur_exp =
        get_expenses_by_category(&conn, "2026-05-01", "2026-05-31", Some("EUR".to_string()))
            .unwrap();
    assert_eq!(eur_exp.len(), 1);
    assert_eq!(eur_exp[0].total_cents, 2_000);

    let usd_exp =
        get_expenses_by_category(&conn, "2026-05-01", "2026-05-31", Some("USD".to_string()))
            .unwrap();
    assert_eq!(usd_exp.len(), 1);
    assert_eq!(usd_exp[0].total_cents, 1_500);

    // Budget status strictly filtered by currency
    upsert_budget(
        &conn,
        UpsertBudgetInput {
            category_id: food_cat.id,
            month: "2026-05".to_string(),
            limit_cents: 10_000,
        },
    )
    .unwrap();
    let b_eur = get_budget_status(&conn, "2026-05", Some("EUR".to_string())).unwrap();
    assert_eq!(b_eur[0].spent_cents, 2_000);
    let b_usd = get_budget_status(&conn, "2026-05", Some("USD".to_string())).unwrap();
    assert_eq!(b_usd[0].spent_cents, 1_500);

    // Balance history strictly filtered by currency
    let h_eur =
        get_balance_history(&conn, None, "2026-05-01", "2026-05-31", Some("EUR".to_string()))
            .unwrap();
    assert_eq!(h_eur.last().unwrap().balance_cents, 8_000);
    let h_usd =
        get_balance_history(&conn, None, "2026-05-01", "2026-05-31", Some("USD".to_string()))
            .unwrap();
    assert_eq!(h_usd.last().unwrap().balance_cents, 3_500);
    // Default currency resolves deterministically to first active account (EUR)
    let h_def = get_balance_history(&conn, None, "2026-05-01", "2026-05-31", None).unwrap();
    assert_eq!(h_def.last().unwrap().balance_cents, 8_000);
}

#[test]
fn test_transfer_validation_overflow_and_independent_status_alto2_basso8() {
    let mut conn = setup_db();
    let eur1 = create_account(
        &conn,
        CreateAccountInput {
            name: "EUR 1".to_string(),
            account_type: AccountType::Checking,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .unwrap();
    let eur2 = create_account(
        &conn,
        CreateAccountInput {
            name: "EUR 2".to_string(),
            account_type: AccountType::Savings,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .unwrap();
    let usd = create_account(
        &conn,
        CreateAccountInput {
            name: "USD".to_string(),
            account_type: AccountType::Checking,
            currency: Some("USD".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .unwrap();

    // Cross-currency transfer rejected
    let err_fx = create_transfer(
        &mut conn,
        CreateTransferInput {
            from_account_id: eur1.id,
            to_account_id: usd.id,
            category_id: None,
            amount_cents: 1_000,
            date: "2026-05-01".to_string(),
            payee: "FX".to_string(),
            notes: None,
            status: None,
        },
    )
    .unwrap_err();
    assert!(err_fx.to_string().contains("valute diverse"));

    // Self-transfer rejected
    let err_self = create_transfer(
        &mut conn,
        CreateTransferInput {
            from_account_id: eur1.id,
            to_account_id: eur1.id,
            category_id: None,
            amount_cents: 1_000,
            date: "2026-05-01".to_string(),
            payee: "Self".to_string(),
            notes: None,
            status: None,
        },
    )
    .unwrap_err();
    assert!(err_self.to_string().contains("diversi"));

    // Valid EUR -> EUR transfer
    let tr = create_transfer(
        &mut conn,
        CreateTransferInput {
            from_account_id: eur1.id,
            to_account_id: eur2.id,
            category_id: None,
            amount_cents: 5_000,
            date: "2026-05-01".to_string(),
            payee: "Giro".to_string(),
            notes: None,
            status: Some(TransactionStatus::Unverified),
        },
    )
    .unwrap();

    // update_transaction to peer's account rejected
    let err_move_self = update_transaction(
        &mut conn,
        UpdateTransactionInput {
            id: tr.outgoing.id,
            account_id: eur2.id,
            category_id: tr.outgoing.category_id,
            amount_cents: -5_000,
            date: "2026-05-01".to_string(),
            payee: "Giro".to_string(),
            notes: String::new(),
            status: TransactionStatus::Unverified,
        },
    )
    .unwrap_err();
    assert!(err_move_self.to_string().contains("diversi"));

    // update_transaction to different currency rejected
    let err_move_fx = update_transaction(
        &mut conn,
        UpdateTransactionInput {
            id: tr.outgoing.id,
            account_id: usd.id,
            category_id: tr.outgoing.category_id,
            amount_cents: -5_000,
            date: "2026-05-01".to_string(),
            payee: "Giro".to_string(),
            notes: String::new(),
            status: TransactionStatus::Unverified,
        },
    )
    .unwrap_err();
    assert!(err_move_fx.to_string().contains("valute diverse"));

    // update_transaction with i64::MIN fails cleanly without panic
    let err_min = update_transaction(
        &mut conn,
        UpdateTransactionInput {
            id: tr.outgoing.id,
            account_id: eur1.id,
            category_id: tr.outgoing.category_id,
            amount_cents: i64::MIN,
            date: "2026-05-01".to_string(),
            payee: "Giro".to_string(),
            notes: String::new(),
            status: TransactionStatus::Unverified,
        },
    )
    .unwrap_err();
    assert!(err_min.to_string().contains("overflow"));

    // BASSO-8: status updates are independent per transfer leg
    update_transaction(
        &mut conn,
        UpdateTransactionInput {
            id: tr.outgoing.id,
            account_id: eur1.id,
            category_id: tr.outgoing.category_id,
            amount_cents: -5_000,
            date: "2026-05-01".to_string(),
            payee: "Giro".to_string(),
            notes: String::new(),
            status: TransactionStatus::Reconciled,
        },
    )
    .unwrap();
    assert_eq!(
        get_transaction(&conn, tr.outgoing.id).unwrap().status,
        TransactionStatus::Reconciled
    );
    assert_eq!(
        get_transaction(&conn, tr.incoming.id).unwrap().status,
        TransactionStatus::Unverified
    );

    set_transaction_status(&mut conn, tr.incoming.id, TransactionStatus::Verified).unwrap();
    assert_eq!(
        get_transaction(&conn, tr.outgoing.id).unwrap().status,
        TransactionStatus::Reconciled
    );
    assert_eq!(
        get_transaction(&conn, tr.incoming.id).unwrap().status,
        TransactionStatus::Verified
    );
}

#[test]
fn test_delete_account_blocked_by_linked_transfers_alto3() {
    let mut conn = setup_db();
    let a1 = create_account(
        &conn,
        CreateAccountInput {
            name: "A1".to_string(),
            account_type: AccountType::Checking,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .unwrap();
    let a2 = create_account(
        &conn,
        CreateAccountInput {
            name: "A2".to_string(),
            account_type: AccountType::Savings,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .unwrap();

    let tr = create_transfer(
        &mut conn,
        CreateTransferInput {
            from_account_id: a1.id,
            to_account_id: a2.id,
            category_id: None,
            amount_cents: 10_000,
            date: "2026-05-01".to_string(),
            payee: "Giro".to_string(),
            notes: None,
            status: None,
        },
    )
    .unwrap();

    let err = delete_account(&mut conn, a1.id).unwrap_err();
    assert!(err.to_string().contains("giroconti collegati"));
    assert!(err.to_string().contains("Archivia"));
    assert!(get_account(&conn, a1.id).is_ok());
    assert!(get_account(&conn, a2.id).is_ok());
    assert!(get_transaction(&conn, tr.outgoing.id).is_ok());

    // After removing the transfer, delete_account succeeds
    delete_transaction(&mut conn, tr.outgoing.id).unwrap();
    delete_account(&mut conn, a1.id).unwrap();
    assert!(get_account(&conn, a1.id).is_err());
}

#[test]
fn test_recurring_execution_schema_v3_anchor_day_and_atomicity_medio5_medio6() {
    let mut conn = setup_db();
    let version: String = conn
        .query_row(
            "SELECT value FROM app_meta WHERE key = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(version, "3");

    let acc = create_account(
        &conn,
        CreateAccountInput {
            name: "Conto".to_string(),
            account_type: AccountType::Checking,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .unwrap();

    // 2026-01-31 -> 2026-02-28 -> 2026-03-31 (no drift!)
    let rule = create_recurring_rule(
        &conn,
        CreateRecurringRuleInput {
            account_id: acc.id,
            to_account_id: None,
            category_id: None,
            amount_cents: -80_000,
            payee: "Affitto".to_string(),
            notes: Some("Fine mese".to_string()),
            frequency: RecurringFrequency::Monthly,
            next_due_date: "2026-01-31".to_string(),
            anchor_day: None,
            is_active: Some(true),
        },
    )
    .unwrap();
    assert_eq!(rule.anchor_day, 31);

    let r1 = execute_recurring_rule(&mut conn, rule.id, None).unwrap();
    assert_eq!(r1.updated_rule.next_due_date, "2026-02-28");
    assert_eq!(r1.updated_rule.anchor_day, 31);

    let r2 = execute_recurring_rule(&mut conn, rule.id, None).unwrap();
    assert_eq!(r2.updated_rule.next_due_date, "2026-03-31");

    // Leap year check: 2024-01-31 -> 2024-02-29 -> 2024-03-31
    let d1 = NaiveDate::from_ymd_opt(2024, 1, 31).unwrap();
    let d2 = RecurringFrequency::Monthly
        .advance_date_with_anchor(d1, 31)
        .unwrap();
    assert_eq!(d2.format("%Y-%m-%d").to_string(), "2024-02-29");
    let d3 = RecurringFrequency::Monthly
        .advance_date_with_anchor(d2, 31)
        .unwrap();
    assert_eq!(d3.format("%Y-%m-%d").to_string(), "2024-03-31");

    // Atomicity check (MEDIO-5): invalid override_date rolls back cleanly without changing next_due_date or creating txs
    let before_count = list_transactions(
        &conn,
        TransactionFilter {
            account_id: Some(acc.id),
            category_id: None,
            status: None,
            start_date: None,
            end_date: None,
            search: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap()
    .len();
    assert!(execute_recurring_rule(&mut conn, rule.id, Some("2026-1-5".to_string())).is_err());
    assert_eq!(
        get_recurring_rule(&conn, rule.id).unwrap().next_due_date,
        "2026-03-31"
    );
    let after_count = list_transactions(
        &conn,
        TransactionFilter {
            account_id: Some(acc.id),
            category_id: None,
            status: None,
            start_date: None,
            end_date: None,
            search: None,
            limit: None,
            offset: None,
        },
    )
    .unwrap()
    .len();
    assert_eq!(before_count, after_count);
}

#[test]
fn test_v010_and_v2_schema_migration_to_v3() {
    let conn = Connection::open_in_memory().unwrap();
    configure_connection(&conn).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE accounts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            account_type TEXT NOT NULL,
            initial_balance_cents INTEGER NOT NULL DEFAULT 0,
            is_archived INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );
        CREATE TABLE recurring_rules (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id INTEGER NOT NULL,
            to_account_id INTEGER NULL,
            category_id INTEGER NULL,
            amount_cents INTEGER NOT NULL,
            payee TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            frequency TEXT NOT NULL,
            next_due_date TEXT NOT NULL,
            is_active INTEGER NOT NULL DEFAULT 1
        );
        INSERT INTO accounts (name, account_type, initial_balance_cents, is_archived, created_at)
        VALUES ('Legacy', 'checking', 1000, 0, '2025-01-01T00:00:00Z');
        INSERT INTO recurring_rules (account_id, to_account_id, category_id, amount_cents, payee, notes, frequency, next_due_date, is_active)
        VALUES (1, NULL, NULL, -5000, 'Affitto', '', 'monthly', '2026-01-31', 1);
        "#,
    )
    .unwrap();

    ensure_schema_migrations(&conn).unwrap();

    let version: String = conn
        .query_row(
            "SELECT value FROM app_meta WHERE key = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(version, "3");

    let acc = get_account(&conn, 1).unwrap();
    assert_eq!(acc.currency, "EUR");
    assert_eq!(acc.account_number, "");

    let rule = get_recurring_rule(&conn, 1).unwrap();
    assert_eq!(rule.anchor_day, 31);
}

#[test]
fn test_strict_date_currency_like_escape_and_max_len_basso2_basso7_medio2() {
    let conn = setup_db();

    // Strict date format
    assert!(validate_date("2026-1-5").is_err());
    assert!(validate_date("2026-01-05").is_ok());

    // Strict ISO-4217 currency
    assert!(validate_currency("E\"U").is_err());
    assert!(validate_currency("EURO").is_err());
    assert!(validate_currency("12A").is_err());
    assert_eq!(validate_currency(" chf ").unwrap(), "CHF");

    // String length limit
    let long_name = "a".repeat(MAX_NAME_LEN + 1);
    assert!(create_account(
        &conn,
        CreateAccountInput {
            name: long_name,
            account_type: AccountType::Cash,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .is_err());

    let acc = create_account(
        &conn,
        CreateAccountInput {
            name: "Main".to_string(),
            account_type: AccountType::Checking,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .unwrap();

    create_transaction(
        &conn,
        CreateTransactionInput {
            account_id: acc.id,
            category_id: None,
            amount_cents: -100,
            date: "2026-05-01".to_string(),
            payee: "Sconto 50%_promo".to_string(),
            notes: None,
            status: None,
        },
    )
    .unwrap();
    create_transaction(
        &conn,
        CreateTransactionInput {
            account_id: acc.id,
            category_id: None,
            amount_cents: -200,
            date: "2026-05-01".to_string(),
            payee: "Sconto 500Xpromo".to_string(),
            notes: None,
            status: None,
        },
    )
    .unwrap();

    // Literal LIKE matching for '%' and '_'
    let found = list_transactions(
        &conn,
        TransactionFilter {
            account_id: None,
            category_id: None,
            status: None,
            start_date: None,
            end_date: None,
            search: Some("50%_".to_string()),
            limit: None,
            offset: None,
        },
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].payee, "Sconto 50%_promo");
}

#[test]
fn test_update_account_currency_blocked_by_linked_transfers_nuovo_medio1() {
    let mut conn = setup_db();
    let a1 = create_account(
        &conn,
        CreateAccountInput {
            name: "A1".to_string(),
            account_type: AccountType::Checking,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .unwrap();
    let a2 = create_account(
        &conn,
        CreateAccountInput {
            name: "A2".to_string(),
            account_type: AccountType::Savings,
            currency: Some("EUR".to_string()),
            account_number: None,
            initial_balance_cents: 0,
        },
    )
    .unwrap();

    let tr = create_transfer(
        &mut conn,
        CreateTransferInput {
            from_account_id: a1.id,
            to_account_id: a2.id,
            category_id: None,
            amount_cents: 5_000,
            date: "2026-05-01".to_string(),
            payee: "Giro".to_string(),
            notes: None,
            status: None,
        },
    )
    .unwrap();

    // Changing currency while linked transfer exists MUST fail
    let err = update_account(
        &mut conn,
        UpdateAccountInput {
            id: a1.id,
            name: a1.name.clone(),
            account_type: a1.account_type.clone(),
            currency: "USD".to_string(),
            account_number: Some(a1.account_number.clone()),
            initial_balance_cents: a1.initial_balance_cents,
            is_archived: a1.is_archived,
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("giroconti collegati"));
    assert_eq!(get_account(&conn, a1.id).unwrap().currency, "EUR");

    // Same-currency update still succeeds even with linked transfers
    let renamed = update_account(
        &mut conn,
        UpdateAccountInput {
            id: a1.id,
            name: "A1 Rinominato".to_string(),
            account_type: a1.account_type.clone(),
            currency: "EUR".to_string(),
            account_number: Some(a1.account_number.clone()),
            initial_balance_cents: a1.initial_balance_cents,
            is_archived: a1.is_archived,
        },
    )
    .unwrap();
    assert_eq!(renamed.name, "A1 Rinominato");

    // After removing the linked transfer, changing currency succeeds
    delete_transaction(&mut conn, tr.outgoing.id).unwrap();
    let updated = update_account(
        &mut conn,
        UpdateAccountInput {
            id: a1.id,
            name: renamed.name,
            account_type: renamed.account_type,
            currency: "USD".to_string(),
            account_number: Some(renamed.account_number),
            initial_balance_cents: renamed.initial_balance_cents,
            is_archived: renamed.is_archived,
        },
    )
    .unwrap();
    assert_eq!(updated.currency, "USD");
}
