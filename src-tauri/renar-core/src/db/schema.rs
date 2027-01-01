use std::collections::HashSet;

use rusqlite::{params, Connection};

use crate::error::MoneyResult;

use super::CURRENT_SCHEMA_VERSION;

pub fn configure_connection(conn: &Connection) -> MoneyResult<()> {
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    Ok(())
}

pub fn init_schema(conn: &Connection) -> MoneyResult<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS accounts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            account_type TEXT NOT NULL CHECK(account_type IN ('checking', 'savings', 'credit_card', 'cash', 'investment')),
            currency TEXT NOT NULL DEFAULT 'EUR',
            account_number TEXT NOT NULL DEFAULT '',
            initial_balance_cents INTEGER NOT NULL DEFAULT 0,
            is_archived INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS categories (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            parent_id INTEGER NULL REFERENCES categories(id) ON DELETE SET NULL,
            kind TEXT NOT NULL CHECK(kind IN ('income', 'expense', 'transfer'))
        );

        CREATE TABLE IF NOT EXISTS transactions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
            category_id INTEGER NULL REFERENCES categories(id) ON DELETE SET NULL,
            amount_cents INTEGER NOT NULL,
            date TEXT NOT NULL,
            payee TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'unverified' CHECK(status IN ('unverified', 'verified', 'reconciled')),
            transfer_peer_id INTEGER NULL REFERENCES transactions(id) ON DELETE SET NULL,
            created_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_transactions_account_date ON transactions(account_id, date);
        CREATE INDEX IF NOT EXISTS idx_transactions_date ON transactions(date);
        CREATE INDEX IF NOT EXISTS idx_transactions_category ON transactions(category_id);

        CREATE TABLE IF NOT EXISTS recurring_rules (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
            to_account_id INTEGER NULL REFERENCES accounts(id) ON DELETE CASCADE,
            category_id INTEGER NULL REFERENCES categories(id) ON DELETE SET NULL,
            amount_cents INTEGER NOT NULL,
            payee TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            frequency TEXT NOT NULL CHECK(frequency IN ('weekly', 'monthly', 'bimonthly', 'quarterly', 'yearly')),
            next_due_date TEXT NOT NULL,
            anchor_day INTEGER NULL,
            is_active INTEGER NOT NULL DEFAULT 1
        );

        CREATE TABLE IF NOT EXISTS budgets (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
            month TEXT NOT NULL,
            limit_cents INTEGER NOT NULL,
            UNIQUE(category_id, month)
        );

        CREATE TABLE IF NOT EXISTS app_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        "#,
    )?;

    conn.execute(
        "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('schema_version', ?1)",
        params![CURRENT_SCHEMA_VERSION],
    )?;

    Ok(())
}

fn table_columns(conn: &Connection, table: &str) -> MoneyResult<HashSet<String>> {
    let mut existing_cols = HashSet::new();
    let sql = format!("PRAGMA table_info({table})");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    for col in rows {
        existing_cols.insert(col?);
    }
    Ok(existing_cols)
}

/// Idempotent additive migrations supporting vault schemas v1 -> v2 -> v3 (`MEDIO-6`).
pub fn ensure_schema_migrations(conn: &Connection) -> MoneyResult<()> {
    init_schema(conn)?;

    // v1 -> v2: accounts.currency, accounts.account_number
    let account_cols = table_columns(conn, "accounts")?;
    if !account_cols.contains("currency") {
        conn.execute(
            "ALTER TABLE accounts ADD COLUMN currency TEXT NOT NULL DEFAULT 'EUR'",
            [],
        )?;
    }
    if !account_cols.contains("account_number") {
        conn.execute(
            "ALTER TABLE accounts ADD COLUMN account_number TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }

    // v2 -> v3: recurring_rules.anchor_day (1..=31) + backfill from next_due_date
    let recurring_cols = table_columns(conn, "recurring_rules")?;
    if !recurring_cols.contains("anchor_day") {
        conn.execute(
            "ALTER TABLE recurring_rules ADD COLUMN anchor_day INTEGER NULL",
            [],
        )?;
    }
    conn.execute(
        "UPDATE recurring_rules
         SET anchor_day = CAST(SUBSTR(next_due_date, 9, 2) AS INTEGER)
         WHERE anchor_day IS NULL AND LENGTH(next_due_date) = 10",
        [],
    )?;
    conn.execute(
        "UPDATE recurring_rules
         SET anchor_day = 1
         WHERE anchor_day IS NULL OR anchor_day < 1 OR anchor_day > 31",
        [],
    )?;

    conn.execute(
        "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('schema_version', ?1)",
        params![CURRENT_SCHEMA_VERSION],
    )?;

    Ok(())
}

pub fn seed_default_categories(conn: &Connection) -> MoneyResult<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM categories", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }

    let defaults = [
        ("Stipendio", "income"),
        ("Bonus", "income"),
        ("Casa/Affitto", "expense"),
        ("Bollette", "expense"),
        ("Spesa Alimentare", "expense"),
        ("Trasporti", "expense"),
        ("Auto/Carburante", "expense"),
        ("Salute", "expense"),
        ("Ristoranti/Tempo Libero", "expense"),
        ("Abbonamenti", "expense"),
        ("Tasse", "expense"),
        ("Altro", "expense"),
        ("Giroconto", "transfer"),
    ];

    let mut stmt =
        conn.prepare("INSERT INTO categories (name, parent_id, kind) VALUES (?1, NULL, ?2)")?;
    for (name, kind) in defaults {
        stmt.execute(params![name, kind])?;
    }
    Ok(())
}
