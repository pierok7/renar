use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{MoneyError, MoneyResult};

use super::{
    accounts::get_account, checked_neg_cents, escape_like_pattern, validate_date, validate_max_len,
    CreateTransactionInput, CreateTransferInput, Transaction, TransactionFilter,
    TransactionStatus, TransferResult, UpdateTransactionInput, MAX_NOTES_LEN, MAX_PAYEE_LEN,
};

fn row_to_transaction(row: &rusqlite::Row) -> rusqlite::Result<Transaction> {
    let status_str: String = row.get(7)?;
    let status = TransactionStatus::from_str(&status_str).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(
            7,
            rusqlite::types::Type::Text,
            Box::new(e),
        )
    })?;
    Ok(Transaction {
        id: row.get(0)?,
        account_id: row.get(1)?,
        category_id: row.get(2)?,
        amount_cents: row.get(3)?,
        date: row.get(4)?,
        payee: row.get(5)?,
        notes: row.get(6)?,
        status,
        transfer_peer_id: row.get(8)?,
        created_at: row.get(9)?,
    })
}

pub fn get_transaction(conn: &Connection, id: i64) -> MoneyResult<Transaction> {
    conn.query_row(
        "SELECT id, account_id, category_id, amount_cents, date, payee, notes, status, transfer_peer_id, created_at FROM transactions WHERE id = ?1",
        params![id],
        row_to_transaction,
    )
    .optional()?
    .ok_or_else(|| MoneyError::NotFound(format!("Movimento id={id} non trovato")))
}

pub fn list_transactions(
    conn: &Connection,
    filter: TransactionFilter,
) -> MoneyResult<Vec<Transaction>> {
    let mut sql = String::from(
        "SELECT id, account_id, category_id, amount_cents, date, payee, notes, status, transfer_peer_id, created_at FROM transactions WHERE 1=1",
    );
    let mut bind_values: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(account_id) = filter.account_id {
        bind_values.push(account_id.into());
        sql.push_str(&format!(" AND account_id = ?{}", bind_values.len()));
    }
    if let Some(category_id) = filter.category_id {
        bind_values.push(category_id.into());
        sql.push_str(&format!(" AND category_id = ?{}", bind_values.len()));
    }
    if let Some(status) = filter.status {
        bind_values.push(status.as_str().to_string().into());
        sql.push_str(&format!(" AND status = ?{}", bind_values.len()));
    }
    if let Some(start_date) = filter.start_date {
        validate_date(&start_date)?;
        bind_values.push(start_date.into());
        sql.push_str(&format!(" AND date >= ?{}", bind_values.len()));
    }
    if let Some(end_date) = filter.end_date {
        validate_date(&end_date)?;
        bind_values.push(end_date.into());
        sql.push_str(&format!(" AND date <= ?{}", bind_values.len()));
    }
    if let Some(search) = filter.search {
        let trimmed = search.trim();
        if !trimmed.is_empty() {
            // Escape SQL LIKE wildcards so '%', '_', and '\' match literally (BASSO-7).
            let escaped = escape_like_pattern(&trimmed.to_lowercase());
            let pattern = format!("%{escaped}%");
            bind_values.push(pattern.into());
            let idx = bind_values.len();
            sql.push_str(&format!(
                " AND (LOWER(payee) LIKE ?{idx} ESCAPE '\\' OR LOWER(notes) LIKE ?{idx} ESCAPE '\\')"
            ));
        }
    }

    sql.push_str(" ORDER BY date DESC, id DESC");

    if let Some(limit) = filter.limit {
        bind_values.push(limit.max(1).into());
        sql.push_str(&format!(" LIMIT ?{}", bind_values.len()));
        if let Some(offset) = filter.offset {
            bind_values.push(offset.max(0).into());
            sql.push_str(&format!(" OFFSET ?{}", bind_values.len()));
        }
    }

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(
        rusqlite::params_from_iter(bind_values.iter()),
        row_to_transaction,
    )?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn create_transaction(
    conn: &Connection,
    input: CreateTransactionInput,
) -> MoneyResult<Transaction> {
    validate_date(&input.date)?;
    let payee = input.payee.trim();
    let notes = input.notes.unwrap_or_default();
    let notes_trimmed = notes.trim();
    validate_max_len("Il beneficiario", payee, MAX_PAYEE_LEN)?;
    validate_max_len("Le note", notes_trimmed, MAX_NOTES_LEN)?;
    let _ = get_account(conn, input.account_id)?;
    let status = input.status.unwrap_or(TransactionStatus::Unverified);
    let created_at = Utc::now().to_rfc3339();

    conn.execute(
        "INSERT INTO transactions (account_id, category_id, amount_cents, date, payee, notes, status, transfer_peer_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8)",
        params![
            input.account_id,
            input.category_id,
            input.amount_cents,
            input.date.trim(),
            payee,
            notes_trimmed,
            status.as_str(),
            created_at
        ],
    )?;
    get_transaction(conn, conn.last_insert_rowid())
}

/// Inserts a transfer atomically using an existing connection or transaction.
pub(crate) fn insert_transfer_in_conn(
    conn: &Connection,
    input: &CreateTransferInput,
) -> MoneyResult<TransferResult> {
    if input.from_account_id == input.to_account_id {
        return Err(MoneyError::Validation(
            "Il conto di origine e destinazione del giroconto devono essere diversi".to_string(),
        ));
    }
    if input.amount_cents <= 0 {
        return Err(MoneyError::Validation(
            "L'importo del giroconto deve essere positivo (> 0)".to_string(),
        ));
    }
    let neg_amount = checked_neg_cents(input.amount_cents)?;
    validate_date(&input.date)?;
    let payee = input.payee.trim();
    let notes = input.notes.as_deref().unwrap_or("").trim();
    validate_max_len("Il beneficiario", payee, MAX_PAYEE_LEN)?;
    validate_max_len("Le note", notes, MAX_NOTES_LEN)?;

    let from_account = get_account(conn, input.from_account_id)?;
    let to_account = get_account(conn, input.to_account_id)?;

    // ALTO-2: cross-currency transfers are forbidden without explicit FX rate modeling
    if from_account.currency != to_account.currency {
        return Err(MoneyError::Validation(format!(
            "Giroconto tra valute diverse non supportato: {} -> {}",
            from_account.currency, to_account.currency
        )));
    }

    let category_id = match input.category_id {
        Some(id) => Some(id),
        None => conn
            .query_row(
                "SELECT id FROM categories WHERE kind = 'transfer' ORDER BY id ASC LIMIT 1",
                [],
                |r| r.get::<_, i64>(0),
            )
            .optional()?,
    };

    let status = input.status.clone().unwrap_or(TransactionStatus::Verified);
    let created_at = Utc::now().to_rfc3339();
    let date = input.date.trim();

    conn.execute(
        "INSERT INTO transactions (account_id, category_id, amount_cents, date, payee, notes, status, transfer_peer_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8)",
        params![
            input.from_account_id,
            category_id,
            neg_amount,
            date,
            payee,
            notes,
            status.as_str(),
            created_at
        ],
    )?;
    let out_id = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO transactions (account_id, category_id, amount_cents, date, payee, notes, status, transfer_peer_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            input.to_account_id,
            category_id,
            input.amount_cents,
            date,
            payee,
            notes,
            status.as_str(),
            out_id,
            created_at
        ],
    )?;
    let in_id = conn.last_insert_rowid();

    conn.execute(
        "UPDATE transactions SET transfer_peer_id = ?1 WHERE id = ?2",
        params![in_id, out_id],
    )?;

    Ok(TransferResult {
        outgoing: get_transaction(conn, out_id)?,
        incoming: get_transaction(conn, in_id)?,
    })
}

pub fn create_transfer(conn: &mut Connection, input: CreateTransferInput) -> MoneyResult<TransferResult> {
    let tx = conn.transaction()?;
    let result = insert_transfer_in_conn(&tx, &input)?;
    tx.commit()?;
    Ok(result)
}

/// Updates a transaction. For transfer legs (`transfer_peer_id = Some(peer_id)`):
/// - Enforces same-currency and non-self-transfer invariants (`ALTO-2`).
/// - Computes peer mirrored amount with `checked_neg()` to avoid `i64::MIN` overflow (`ALTO-2`).
/// - Reconciliation `status` is intentionally kept **independent per leg** (`BASSO-8`), because
///   each leg belongs to a different account with its own bank statement timing/reconciliation.
pub fn update_transaction(
    conn: &mut Connection,
    input: UpdateTransactionInput,
) -> MoneyResult<Transaction> {
    validate_date(&input.date)?;
    let payee = input.payee.trim();
    let notes = input.notes.trim();
    validate_max_len("Il beneficiario", payee, MAX_PAYEE_LEN)?;
    validate_max_len("Le note", notes, MAX_NOTES_LEN)?;

    // NUOVO-BASSO-3: perform preliminary reads and invariant checks inside the transaction
    let tx = conn.transaction()?;
    let existing = get_transaction(&tx, input.id)?;
    let new_account = get_account(&tx, input.account_id)?;

    let peer_neg_amount = if let Some(peer_id) = existing.transfer_peer_id {
        let peer = get_transaction(&tx, peer_id)?;
        let peer_account = get_account(&tx, peer.account_id)?;
        if input.account_id == peer.account_id {
            return Err(MoneyError::Validation(
                "Il conto di origine e destinazione del giroconto devono essere diversi".to_string(),
            ));
        }
        if new_account.currency != peer_account.currency {
            return Err(MoneyError::Validation(format!(
                "Giroconto tra valute diverse non supportato: {} -> {}",
                new_account.currency, peer_account.currency
            )));
        }
        Some(checked_neg_cents(input.amount_cents)?)
    } else {
        None
    };

    tx.execute(
        "UPDATE transactions SET account_id = ?1, category_id = ?2, amount_cents = ?3, date = ?4, payee = ?5, notes = ?6, status = ?7 WHERE id = ?8",
        params![
            input.account_id,
            input.category_id,
            input.amount_cents,
            input.date.trim(),
            payee,
            notes,
            input.status.as_str(),
            input.id
        ],
    )?;

    if let (Some(peer_id), Some(neg_amount)) = (existing.transfer_peer_id, peer_neg_amount) {
        // Keep `status` untouched on the peer leg: reconciliation is per-account (BASSO-8).
        tx.execute(
            "UPDATE transactions SET category_id = ?1, amount_cents = ?2, date = ?3, payee = ?4, notes = ?5 WHERE id = ?6",
            params![
                input.category_id,
                neg_amount,
                input.date.trim(),
                payee,
                notes,
                peer_id
            ],
        )?;
    }

    tx.commit()?;
    get_transaction(conn, input.id)
}

pub fn delete_transaction(conn: &mut Connection, id: i64) -> MoneyResult<()> {
    let existing = get_transaction(conn, id)?;
    let tx = conn.transaction()?;

    if let Some(peer_id) = existing.transfer_peer_id {
        tx.execute(
            "UPDATE transactions SET transfer_peer_id = NULL WHERE id IN (?1, ?2)",
            params![id, peer_id],
        )?;
        tx.execute("DELETE FROM transactions WHERE id = ?1", params![peer_id])?;
    }
    tx.execute("DELETE FROM transactions WHERE id = ?1", params![id])?;

    tx.commit()?;
    Ok(())
}

/// Updates reconciliation status for a single transaction leg.
/// For transfers, `status` is intentionally independent per leg (`BASSO-8`) because each
/// leg reconciles against its own bank statement.
pub fn set_transaction_status(
    conn: &mut Connection,
    id: i64,
    status: TransactionStatus,
) -> MoneyResult<Transaction> {
    let _existing = get_transaction(conn, id)?;
    conn.execute(
        "UPDATE transactions SET status = ?1 WHERE id = ?2",
        params![status.as_str(), id],
    )?;
    get_transaction(conn, id)
}
