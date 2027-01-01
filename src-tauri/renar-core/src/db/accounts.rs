use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{MoneyError, MoneyResult};

use super::{
    validate_currency, validate_max_len, Account, AccountType, CreateAccountInput,
    UpdateAccountInput, MAX_ACCOUNT_NUMBER_LEN, MAX_NAME_LEN,
};

fn row_to_account(row: &rusqlite::Row) -> rusqlite::Result<Account> {
    let account_type_str: String = row.get(2)?;
    let account_type = AccountType::from_str(&account_type_str).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(
            2,
            rusqlite::types::Type::Text,
            Box::new(e),
        )
    })?;
    Ok(Account {
        id: row.get(0)?,
        name: row.get(1)?,
        account_type,
        currency: row.get(3)?,
        account_number: row.get(4)?,
        initial_balance_cents: row.get(5)?,
        is_archived: row.get::<_, i64>(6)? != 0,
        created_at: row.get(7)?,
    })
}

pub fn list_accounts(conn: &Connection, include_archived: bool) -> MoneyResult<Vec<Account>> {
    let sql = if include_archived {
        "SELECT id, name, account_type, currency, account_number, initial_balance_cents, is_archived, created_at FROM accounts ORDER BY is_archived ASC, name ASC"
    } else {
        "SELECT id, name, account_type, currency, account_number, initial_balance_cents, is_archived, created_at FROM accounts WHERE is_archived = 0 ORDER BY name ASC"
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], row_to_account)?;
    let mut result = Vec::new();
    for r in rows {
        result.push(r?);
    }
    Ok(result)
}

pub fn get_account(conn: &Connection, id: i64) -> MoneyResult<Account> {
    conn.query_row(
        "SELECT id, name, account_type, currency, account_number, initial_balance_cents, is_archived, created_at FROM accounts WHERE id = ?1",
        params![id],
        row_to_account,
    )
    .optional()?
    .ok_or_else(|| MoneyError::NotFound(format!("Conto id={id} non trovato")))
}

pub fn create_account(conn: &Connection, input: CreateAccountInput) -> MoneyResult<Account> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(MoneyError::Validation(
            "Il nome del conto non può essere vuoto".to_string(),
        ));
    }
    validate_max_len("Il nome del conto", name, MAX_NAME_LEN)?;

    let currency = match input.currency.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => validate_currency(c)?,
        None => "EUR".to_string(),
    };
    let account_number = input
        .account_number
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    validate_max_len("Il numero conto", &account_number, MAX_ACCOUNT_NUMBER_LEN)?;

    let created_at = Utc::now().to_rfc3339();

    conn.execute(
        "INSERT INTO accounts (name, account_type, currency, account_number, initial_balance_cents, is_archived, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)",
        params![
            name,
            input.account_type.as_str(),
            currency,
            account_number,
            input.initial_balance_cents,
            created_at
        ],
    )?;
    let id = conn.last_insert_rowid();
    get_account(conn, id)
}

pub fn update_account(conn: &mut Connection, input: UpdateAccountInput) -> MoneyResult<Account> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(MoneyError::Validation(
            "Il nome del conto non può essere vuoto".to_string(),
        ));
    }
    validate_max_len("Il nome del conto", name, MAX_NAME_LEN)?;

    let currency = validate_currency(&input.currency)?;
    let account_number = input
        .account_number
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    validate_max_len("Il numero conto", &account_number, MAX_ACCOUNT_NUMBER_LEN)?;

    let tx = conn.transaction()?;
    let existing_currency: String = tx
        .query_row(
            "SELECT currency FROM accounts WHERE id = ?1",
            params![input.id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| MoneyError::NotFound(format!("Conto id={} non trovato", input.id)))?;

    // NUOVO-MEDIO-1: prevent changing currency on an account that has linked transfers to other accounts
    if existing_currency.to_ascii_uppercase() != currency {
        let linked_transfers: i64 = tx.query_row(
            "SELECT COUNT(DISTINCT t1.id) FROM transactions t1
             JOIN transactions t2 ON (t1.transfer_peer_id = t2.id OR t2.transfer_peer_id = t1.id)
             WHERE t1.account_id = ?1 AND t2.account_id != ?1",
            params![input.id],
            |r| r.get(0),
        )?;
        if linked_transfers > 0 {
            return Err(MoneyError::Validation(format!(
                "Impossibile cambiare la valuta del conto da {existing_currency} a {currency}: sono presenti {linked_transfers} giroconti collegati ad altri conti. Gestisci prima i giroconti oppure crea un nuovo conto in {currency}."
            )));
        }
    }

    tx.execute(
        "UPDATE accounts SET name = ?1, account_type = ?2, currency = ?3, account_number = ?4, initial_balance_cents = ?5, is_archived = ?6 WHERE id = ?7",
        params![
            name,
            input.account_type.as_str(),
            currency,
            account_number,
            input.initial_balance_cents,
            if input.is_archived { 1 } else { 0 },
            input.id
        ],
    )?;
    let updated = get_account(&tx, input.id)?;
    tx.commit()?;
    Ok(updated)
}

pub fn archive_account(conn: &Connection, id: i64, archived: bool) -> MoneyResult<Account> {
    let affected = conn.execute(
        "UPDATE accounts SET is_archived = ?1 WHERE id = ?2",
        params![if archived { 1 } else { 0 }, id],
    )?;
    if affected == 0 {
        return Err(MoneyError::NotFound(format!("Conto id={id} non trovato")));
    }
    get_account(conn, id)
}

/// Deletes an account atomically. Blocks deletion if any transfer legs link this account
/// to another account, preventing orphaned peer legs (`ALTO-3`).
pub fn delete_account(conn: &mut Connection, id: i64) -> MoneyResult<()> {
    let tx = conn.transaction()?;

    let exists: Option<i64> = tx
        .query_row("SELECT id FROM accounts WHERE id = ?1", params![id], |r| r.get(0))
        .optional()?;
    if exists.is_none() {
        return Err(MoneyError::NotFound(format!("Conto id={id} non trovato")));
    }

    // NUOVO-BASSO-3: symmetric check prevents orphaned transfer_peer_id in either direction
    let linked_transfers: i64 = tx.query_row(
        "SELECT COUNT(DISTINCT t1.id) FROM transactions t1
         JOIN transactions t2 ON (t1.transfer_peer_id = t2.id OR t2.transfer_peer_id = t1.id)
         WHERE t1.account_id = ?1 AND t2.account_id != ?1",
        params![id],
        |r| r.get(0),
    )?;
    if linked_transfers > 0 {
        return Err(MoneyError::Validation(format!(
            "Impossibile eliminare il conto: sono presenti {linked_transfers} giroconti collegati ad altri conti. Archivia il conto (consigliato) oppure elimina prima i giroconti collegati."
        )));
    }

    tx.execute("DELETE FROM accounts WHERE id = ?1", params![id])?;
    tx.commit()?;
    Ok(())
}
