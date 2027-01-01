use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{MoneyError, MoneyResult};

use super::{
    checked_sub_cents, resolve_report_currency, validate_budget_month, validate_max_len, Budget,
    BudgetStatusItem, Category, CategoryKind, CreateCategoryInput, UpdateCategoryInput,
    UpsertBudgetInput, MAX_NAME_LEN,
};

// ============================================================================
// Categories CRUD
// ============================================================================

fn row_to_category(row: &rusqlite::Row) -> rusqlite::Result<Category> {
    let kind_str: String = row.get(3)?;
    let kind = CategoryKind::from_str(&kind_str).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(e),
        )
    })?;
    Ok(Category {
        id: row.get(0)?,
        name: row.get(1)?,
        parent_id: row.get(2)?,
        kind,
    })
}

pub fn list_categories(conn: &Connection) -> MoneyResult<Vec<Category>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, parent_id, kind FROM categories ORDER BY kind ASC, name ASC",
    )?;
    let rows = stmt.query_map([], row_to_category)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_category(conn: &Connection, id: i64) -> MoneyResult<Category> {
    conn.query_row(
        "SELECT id, name, parent_id, kind FROM categories WHERE id = ?1",
        params![id],
        row_to_category,
    )
    .optional()?
    .ok_or_else(|| MoneyError::NotFound(format!("Categoria id={id} non trovata")))
}

pub fn create_category(conn: &Connection, input: CreateCategoryInput) -> MoneyResult<Category> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(MoneyError::Validation(
            "Il nome della categoria non può essere vuoto".to_string(),
        ));
    }
    validate_max_len("Il nome della categoria", name, MAX_NAME_LEN)?;
    conn.execute(
        "INSERT INTO categories (name, parent_id, kind) VALUES (?1, ?2, ?3)",
        params![name, input.parent_id, input.kind.as_str()],
    )?;
    get_category(conn, conn.last_insert_rowid())
}

pub fn update_category(conn: &Connection, input: UpdateCategoryInput) -> MoneyResult<Category> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(MoneyError::Validation(
            "Il nome della categoria non può essere vuoto".to_string(),
        ));
    }
    validate_max_len("Il nome della categoria", name, MAX_NAME_LEN)?;
    if input.parent_id == Some(input.id) {
        return Err(MoneyError::Validation(
            "Una categoria non può essere genitore di se stessa".to_string(),
        ));
    }
    let affected = conn.execute(
        "UPDATE categories SET name = ?1, parent_id = ?2, kind = ?3 WHERE id = ?4",
        params![name, input.parent_id, input.kind.as_str(), input.id],
    )?;
    if affected == 0 {
        return Err(MoneyError::NotFound(format!(
            "Categoria id={} non trovata",
            input.id
        )));
    }
    get_category(conn, input.id)
}

pub fn delete_category(conn: &Connection, id: i64) -> MoneyResult<()> {
    let affected = conn.execute("DELETE FROM categories WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(MoneyError::NotFound(format!(
            "Categoria id={id} non trovata"
        )));
    }
    Ok(())
}

// ============================================================================
// Budgets
// ============================================================================

pub fn list_budgets(conn: &Connection) -> MoneyResult<Vec<Budget>> {
    let mut stmt = conn.prepare(
        "SELECT id, category_id, month, limit_cents FROM budgets ORDER BY month DESC, category_id ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Budget {
            id: row.get(0)?,
            category_id: row.get(1)?,
            month: row.get(2)?,
            limit_cents: row.get(3)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn upsert_budget(conn: &Connection, input: UpsertBudgetInput) -> MoneyResult<Budget> {
    validate_budget_month(&input.month)?;
    if input.limit_cents < 0 {
        return Err(MoneyError::Validation(
            "Il limite di budget non può essere negativo".to_string(),
        ));
    }
    let _ = get_category(conn, input.category_id)?;

    conn.execute(
        r#"
        INSERT INTO budgets (category_id, month, limit_cents)
        VALUES (?1, ?2, ?3)
        ON CONFLICT(category_id, month) DO UPDATE SET limit_cents = excluded.limit_cents
        "#,
        params![input.category_id, input.month, input.limit_cents],
    )?;

    conn.query_row(
        "SELECT id, category_id, month, limit_cents FROM budgets WHERE category_id = ?1 AND month = ?2",
        params![input.category_id, input.month],
        |row| {
            Ok(Budget {
                id: row.get(0)?,
                category_id: row.get(1)?,
                month: row.get(2)?,
                limit_cents: row.get(3)?,
            })
        },
    )
    .map_err(MoneyError::from)
}

pub fn delete_budget(conn: &Connection, id: i64) -> MoneyResult<()> {
    let affected = conn.execute("DELETE FROM budgets WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(MoneyError::NotFound(format!("Budget id={id} non trovato")));
    }
    Ok(())
}

/// Computes budget spending strictly filtered by ISO-4217 currency (`ALTO-1`).
pub fn get_budget_status(
    conn: &Connection,
    month: &str,
    currency: Option<String>,
) -> MoneyResult<Vec<BudgetStatusItem>> {
    validate_budget_month(month)?;
    if month == "*" {
        return Err(MoneyError::Validation(
            "Specificare un mese YYYY-MM per calcolare lo stato del budget".to_string(),
        ));
    }

    let target_currency = resolve_report_currency(conn, currency.as_deref())?;

    // Load applicable budgets: specific YYYY-MM overrides '*' for the same category_id
    let mut stmt = conn.prepare(
        "SELECT b.id, b.category_id, c.name, b.month, b.limit_cents
         FROM budgets b
         JOIN categories c ON c.id = b.category_id
         WHERE b.month = ?1 OR b.month = '*'",
    )?;
    let rows = stmt.query_map(params![month], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
        ))
    })?;

    let mut effective: HashMap<i64, (i64, String, String, i64)> = HashMap::new();
    for r in rows {
        let (bid, cid, cname, bmonth, limit) = r?;
        match effective.get(&cid) {
            Some((_, _, existing_month, _)) if existing_month == month => {}
            _ => {
                effective.insert(cid, (bid, cname, bmonth, limit));
            }
        }
    }

    let month_prefix = format!("{month}-%");
    let mut spent_stmt = conn.prepare(
        "SELECT t.category_id, COALESCE(SUM(ABS(t.amount_cents)), 0)
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id
         WHERE t.date LIKE ?1
           AND t.amount_cents < 0
           AND t.transfer_peer_id IS NULL
           AND t.category_id IS NOT NULL
           AND a.currency = ?2
         GROUP BY t.category_id",
    )?;
    let spent_rows = spent_stmt.query_map(params![month_prefix, target_currency], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
    })?;
    let mut spent_map: HashMap<i64, i64> = HashMap::new();
    for r in spent_rows {
        let (cid, total) = r?;
        spent_map.insert(cid, total);
    }

    let mut result = Vec::new();
    for (cid, (bid, cname, bmonth, limit)) in effective {
        let spent_cents = *spent_map.get(&cid).unwrap_or(&0);
        let remaining_cents = checked_sub_cents(limit, spent_cents, "remaining_cents")?;
        let percent_used = if limit > 0 {
            (spent_cents as f64 / limit as f64) * 100.0
        } else if spent_cents > 0 {
            100.0
        } else {
            0.0
        };
        result.push(BudgetStatusItem {
            budget_id: bid,
            category_id: cid,
            category_name: cname,
            month: bmonth,
            limit_cents: limit,
            spent_cents,
            remaining_cents,
            percent_used,
        });
    }

    result.sort_by(|a, b| a.category_name.cmp(&b.category_name));
    Ok(result)
}
