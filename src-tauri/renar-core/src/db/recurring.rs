use chrono::{Datelike, Days, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{MoneyError, MoneyResult};

use super::{
    accounts::get_account,
    transactions::{create_transaction, insert_transfer_in_conn},
    validate_date, validate_max_len, CreateRecurringRuleInput, CreateTransactionInput,
    CreateTransferInput, ExecuteRecurringResult, RecurringFrequency, RecurringRule,
    TransactionStatus, UpcomingRecurringItem, UpdateRecurringRuleInput, MAX_NOTES_LEN,
    MAX_PAYEE_LEN,
};

fn row_to_recurring_rule(row: &rusqlite::Row) -> rusqlite::Result<RecurringRule> {
    let freq_str: String = row.get(7)?;
    let frequency = RecurringFrequency::from_str(&freq_str).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(
            7,
            rusqlite::types::Type::Text,
            Box::new(e),
        )
    })?;
    let next_due_date: String = row.get(8)?;
    let raw_anchor: Option<i64> = row.get(9)?;
    let anchor_day = raw_anchor
        .and_then(|v| if (1..=31).contains(&v) { Some(v as u32) } else { None })
        .or_else(|| NaiveDate::parse_from_str(&next_due_date, "%Y-%m-%d").ok().map(|d| d.day()))
        .unwrap_or(1);

    Ok(RecurringRule {
        id: row.get(0)?,
        account_id: row.get(1)?,
        to_account_id: row.get(2)?,
        category_id: row.get(3)?,
        amount_cents: row.get(4)?,
        payee: row.get(5)?,
        notes: row.get(6)?,
        frequency,
        next_due_date,
        anchor_day,
        is_active: row.get::<_, i64>(10)? != 0,
    })
}

pub fn list_recurring_rules(conn: &Connection) -> MoneyResult<Vec<RecurringRule>> {
    let mut stmt = conn.prepare(
        "SELECT id, account_id, to_account_id, category_id, amount_cents, payee, notes, frequency, next_due_date, anchor_day, is_active
         FROM recurring_rules
         ORDER BY is_active DESC, next_due_date ASC",
    )?;
    let rows = stmt.query_map([], row_to_recurring_rule)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_recurring_rule(conn: &Connection, id: i64) -> MoneyResult<RecurringRule> {
    conn.query_row(
        "SELECT id, account_id, to_account_id, category_id, amount_cents, payee, notes, frequency, next_due_date, anchor_day, is_active
         FROM recurring_rules WHERE id = ?1",
        params![id],
        row_to_recurring_rule,
    )
    .optional()?
    .ok_or_else(|| MoneyError::NotFound(format!("Regola scadenzario id={id} non trovata")))
}

fn resolve_anchor_day(input_anchor: Option<u32>, due_date: NaiveDate) -> MoneyResult<u32> {
    match input_anchor {
        Some(day) if (1..=31).contains(&day) => Ok(day),
        Some(day) => Err(MoneyError::Validation(format!(
            "anchor_day non valido ({day}): atteso valore tra 1 e 31"
        ))),
        None => Ok(due_date.day()),
    }
}

pub fn create_recurring_rule(
    conn: &Connection,
    input: CreateRecurringRuleInput,
) -> MoneyResult<RecurringRule> {
    let due_date = validate_date(&input.next_due_date)?;
    let anchor_day = resolve_anchor_day(input.anchor_day, due_date)?;
    let payee = input.payee.trim();
    let notes = input.notes.unwrap_or_default();
    let notes_trimmed = notes.trim();
    validate_max_len("Il beneficiario", payee, MAX_PAYEE_LEN)?;
    validate_max_len("Le note", notes_trimmed, MAX_NOTES_LEN)?;

    let from_account = get_account(conn, input.account_id)?;
    if let Some(to_id) = input.to_account_id {
        if to_id == input.account_id {
            return Err(MoneyError::Validation(
                "Conto origine e destinazione devono essere diversi".to_string(),
            ));
        }
        let to_account = get_account(conn, to_id)?;
        if from_account.currency != to_account.currency {
            return Err(MoneyError::Validation(format!(
                "Giroconto ricorrente tra valute diverse non supportato: {} -> {}",
                from_account.currency, to_account.currency
            )));
        }
    }

    conn.execute(
        "INSERT INTO recurring_rules (account_id, to_account_id, category_id, amount_cents, payee, notes, frequency, next_due_date, anchor_day, is_active)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            input.account_id,
            input.to_account_id,
            input.category_id,
            input.amount_cents,
            payee,
            notes_trimmed,
            input.frequency.as_str(),
            input.next_due_date.trim(),
            anchor_day as i64,
            if input.is_active.unwrap_or(true) { 1 } else { 0 }
        ],
    )?;
    get_recurring_rule(conn, conn.last_insert_rowid())
}

pub fn update_recurring_rule(
    conn: &Connection,
    input: UpdateRecurringRuleInput,
) -> MoneyResult<RecurringRule> {
    let due_date = validate_date(&input.next_due_date)?;
    let anchor_day = resolve_anchor_day(input.anchor_day, due_date)?;
    let payee = input.payee.trim();
    let notes = input.notes.trim();
    validate_max_len("Il beneficiario", payee, MAX_PAYEE_LEN)?;
    validate_max_len("Le note", notes, MAX_NOTES_LEN)?;

    let from_account = get_account(conn, input.account_id)?;
    if let Some(to_id) = input.to_account_id {
        if to_id == input.account_id {
            return Err(MoneyError::Validation(
                "Conto origine e destinazione devono essere diversi".to_string(),
            ));
        }
        let to_account = get_account(conn, to_id)?;
        if from_account.currency != to_account.currency {
            return Err(MoneyError::Validation(format!(
                "Giroconto ricorrente tra valute diverse non supportato: {} -> {}",
                from_account.currency, to_account.currency
            )));
        }
    }

    let affected = conn.execute(
        "UPDATE recurring_rules
         SET account_id = ?1, to_account_id = ?2, category_id = ?3, amount_cents = ?4, payee = ?5, notes = ?6, frequency = ?7, next_due_date = ?8, anchor_day = ?9, is_active = ?10
         WHERE id = ?11",
        params![
            input.account_id,
            input.to_account_id,
            input.category_id,
            input.amount_cents,
            payee,
            notes,
            input.frequency.as_str(),
            input.next_due_date.trim(),
            anchor_day as i64,
            if input.is_active { 1 } else { 0 },
            input.id
        ],
    )?;
    if affected == 0 {
        return Err(MoneyError::NotFound(format!(
            "Regola scadenzario id={} non trovata",
            input.id
        )));
    }
    get_recurring_rule(conn, input.id)
}

pub fn delete_recurring_rule(conn: &Connection, id: i64) -> MoneyResult<()> {
    let affected = conn.execute("DELETE FROM recurring_rules WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(MoneyError::NotFound(format!(
            "Regola scadenzario id={id} non trovata"
        )));
    }
    Ok(())
}

pub fn get_upcoming_recurring(
    conn: &Connection,
    days_ahead: i64,
    reference_date: Option<NaiveDate>,
) -> MoneyResult<Vec<UpcomingRecurringItem>> {
    let today = reference_date.unwrap_or_else(|| Utc::now().date_naive());
    let horizon = today
        .checked_add_days(Days::new(days_ahead.max(0) as u64))
        .ok_or_else(|| MoneyError::Validation("Orizzonte giorni non valido".to_string()))?;

    let rules = list_recurring_rules(conn)?;
    let mut items = Vec::new();
    for rule in rules {
        if !rule.is_active {
            continue;
        }
        let due = validate_date(&rule.next_due_date)?;
        if due <= horizon {
            let days_until_due = (due - today).num_days();
            items.push(UpcomingRecurringItem {
                rule,
                is_overdue: due < today,
                days_until_due,
            });
        }
    }
    Ok(items)
}

/// Executes a recurring rule **atomically** inside a single SQLite transaction (`MEDIO-5`),
/// using `anchor_day` to prevent end-of-month drift (`MEDIO-6`).
pub fn execute_recurring_rule(
    conn: &mut Connection,
    rule_id: i64,
    override_date: Option<String>,
) -> MoneyResult<ExecuteRecurringResult> {
    let tx = conn.transaction()?;

    let rule = get_recurring_rule(&tx, rule_id)?;
    let exec_date = match override_date {
        Some(d) => {
            validate_date(&d)?;
            d.trim().to_string()
        }
        None => rule.next_due_date.clone(),
    };

    let current_due = validate_date(&rule.next_due_date)?;
    let next_due = rule
        .frequency
        .advance_date_with_anchor(current_due, rule.anchor_day)?;
    let next_due_str = next_due.format("%Y-%m-%d").to_string();

    let created_transactions = if let Some(to_account_id) = rule.to_account_id {
        let abs_amount = rule
            .amount_cents
            .checked_abs()
            .ok_or_else(|| MoneyError::Validation("Importo ricorrenza non valido (overflow)".to_string()))?;
        let transfer = insert_transfer_in_conn(
            &tx,
            &CreateTransferInput {
                from_account_id: rule.account_id,
                to_account_id,
                category_id: rule.category_id,
                amount_cents: abs_amount,
                date: exec_date,
                payee: rule.payee.clone(),
                notes: Some(rule.notes.clone()),
                status: Some(TransactionStatus::Unverified),
            },
        )?;
        vec![transfer.outgoing, transfer.incoming]
    } else {
        let created = create_transaction(
            &tx,
            CreateTransactionInput {
                account_id: rule.account_id,
                category_id: rule.category_id,
                amount_cents: rule.amount_cents,
                date: exec_date,
                payee: rule.payee.clone(),
                notes: Some(rule.notes.clone()),
                status: Some(TransactionStatus::Unverified),
            },
        )?;
        vec![created]
    };

    tx.execute(
        "UPDATE recurring_rules SET next_due_date = ?1 WHERE id = ?2",
        params![next_due_str, rule_id],
    )?;

    let updated_rule = get_recurring_rule(&tx, rule_id)?;
    tx.commit()?;

    Ok(ExecuteRecurringResult {
        created_transactions,
        updated_rule,
    })
}
