use crate::{
    error::AppError,
    middleware::auth::AuthUser,
    state::SharedState,
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

#[derive(Debug, Deserialize)]
pub struct DebtFilterQuery {
    pub status: Option<String>,
    #[serde(rename = "customerId")]
    pub customer_id: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateDebtPayload {
    pub customer_id: i32,
    pub total_amount: Decimal,
    pub due_date: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayDebtPayload {
    pub amount: Decimal,
    pub method: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCreditLimitPayload {
    pub credit_limit: Decimal,
}

pub async fn get_debts(
    State(state): State<SharedState>,
    auth: AuthUser,
    Query(query): Query<DebtFilterQuery>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["customer.select", "customer.manage", "transaction.create", "report.view"])?;

    let status_filter = query.status.filter(|s| !s.trim().is_empty());

    let rows = sqlx::query(
        r#"
        SELECT d.id, d."customerId", d."saleId", d."totalAmount", d."paidAmount", d."remainingAmount",
               d.status, d."dueDate", d.notes, d."createdAt", d."updatedAt",
               c.name as customer_name, c.phone as customer_phone, COALESCE(c."creditLimit", 0) as credit_limit,
               s."receiptNumber" as receipt_number,
               COALESCE(
                   json_agg(
                       json_build_object(
                           'id', dp.id,
                           'amount', dp.amount,
                           'method', dp.method,
                           'notes', dp.notes,
                           'paidAt', dp."paidAt",
                           'userName', u.name
                       ) ORDER BY dp."paidAt" DESC
                   ) FILTER (WHERE dp.id IS NOT NULL),
                   '[]'::json
               ) as payments
        FROM customer_debts d
        JOIN customers c ON c.id = d."customerId"
        LEFT JOIN sales s ON s.id = d."saleId"
        LEFT JOIN debt_payments dp ON dp."debtId" = d.id
        LEFT JOIN users u ON u.id = dp."userId"
        WHERE ($1::text IS NULL OR d.status = $1)
          AND ($2::int IS NULL OR d."customerId" = $2)
        GROUP BY d.id, c.id, s.id
        ORDER BY CASE WHEN d.status = 'PAID' THEN 1 ELSE 0 END, d."dueDate" ASC NULLS LAST, d."createdAt" DESC
        LIMIT 200
        "#,
    )
    .bind(status_filter)
    .bind(query.customer_id)
    .fetch_all(&state.db)
    .await?;

    let mut total_outstanding = Decimal::ZERO;
    let mut overdue_count: i64 = 0;
    let today = chrono::Local::now().date_naive();

    let mut list = Vec::with_capacity(rows.len());
    for r in rows {
        let remaining: Decimal = r.get("remainingAmount");
        let status: String = r.get("status");
        let due_date: Option<NaiveDate> = r.get("dueDate");
        let is_overdue = status != "PAID" && due_date.map(|d| d < today).unwrap_or(false);
        if status != "PAID" {
            total_outstanding += remaining;
        }
        if is_overdue {
            overdue_count += 1;
        }

        list.push(json!({
            "id": r.get::<i32, _>("id"),
            "customerId": r.get::<i32, _>("customerId"),
            "saleId": r.get::<Option<i32>, _>("saleId"),
            "receiptNumber": r.get::<Option<String>, _>("receipt_number"),
            "customer": {
                "name": r.get::<String, _>("customer_name"),
                "phone": r.get::<Option<String>, _>("customer_phone"),
                "creditLimit": r.get::<Decimal, _>("credit_limit"),
            },
            "totalAmount": r.get::<Decimal, _>("totalAmount"),
            "paidAmount": r.get::<Decimal, _>("paidAmount"),
            "remainingAmount": remaining,
            "status": status,
            "dueDate": due_date,
            "isOverdue": is_overdue,
            "notes": r.get::<Option<String>, _>("notes"),
            "createdAt": r.get::<chrono::NaiveDateTime, _>("createdAt"),
            "payments": r.get::<Value, _>("payments"),
        }));
    }

    Ok(Json(json!({
        "summary": {
            "totalOutstanding": total_outstanding,
            "overdueCount": overdue_count,
            "activeCount": list.iter().filter(|d| d["status"] != "PAID").count(),
        },
        "debts": list,
    })))
}

pub async fn create_debt(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<CreateDebtPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["customer.manage", "transaction.create"])?;

    if payload.total_amount <= Decimal::ZERO {
        return Err(AppError::BadRequest("Nominal kasbon harus lebih dari Rp 0".to_string()));
    }

    let due_date = match payload.due_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => Some(
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map_err(|_| AppError::BadRequest("Format jatuh tempo harus YYYY-MM-DD".to_string()))?,
        ),
        None => Some(chrono::Local::now().date_naive() + chrono::Duration::days(14)),
    };

    let mut tx = state.db.begin().await?;

    // Row-lock customer inside transaction to prevent concurrent kasbon creations bypassing creditLimit
    let cust_row = sqlx::query(
        r#"SELECT id, name, COALESCE("creditLimit", 0) as credit_limit FROM customers WHERE id = $1 AND COALESCE("isActive", true) = true FOR UPDATE"#,
    )
    .bind(payload.customer_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Pelanggan tidak ditemukan".to_string()))?;

    let credit_limit: Decimal = cust_row.get("credit_limit");
    if credit_limit > Decimal::ZERO {
        let current_outstanding: Decimal = sqlx::query_scalar(
            r#"SELECT COALESCE(SUM("remainingAmount"), 0) FROM customer_debts WHERE "customerId" = $1 AND status NOT IN ('PAID', 'CANCELLED')"#,
        )
        .bind(payload.customer_id)
        .fetch_one(&mut *tx)
        .await?;
        if current_outstanding + payload.total_amount > credit_limit {
            return Err(AppError::BadRequest(format!(
                "Melebihi batas limit kasbon pelanggan (Limit: Rp {}, Sisa piutang aktif: Rp {})",
                credit_limit, current_outstanding
            )));
        }
    }

    let id: i32 = sqlx::query_scalar(
        r#"
        INSERT INTO customer_debts ("customerId", "totalAmount", "paidAmount", "remainingAmount", status, "dueDate", notes, "createdAt", "updatedAt")
        VALUES ($1, $2, 0, $2, 'UNPAID', $3, $4, NOW(), NOW())
        RETURNING id
        "#,
    )
    .bind(payload.customer_id)
    .bind(payload.total_amount)
    .bind(due_date)
    .bind(payload.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .fetch_one(&mut *tx)
    .await?;

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'CREATE', 'CustomerDebt', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(json!({ "customerId": payload.customer_id, "amount": payload.total_amount }).to_string())
    .execute(&mut *tx)
    .await
    {
        tracing::warn!("Failed to write audit log for create_debt: {:?}", e);
    }

    tx.commit().await?;

    Ok(Json(json!({
        "id": id,
        "message": "Catatan kasbon berhasil dibuat"
    })))
}

pub async fn pay_debt(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
    Json(payload): Json<PayDebtPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["customer.manage", "transaction.create", "cash.reconcile"])?;

    if payload.amount <= Decimal::ZERO {
        return Err(AppError::BadRequest("Nominal pembayaran harus lebih dari Rp 0".to_string()));
    }

    let method = payload
        .method
        .as_deref()
        .unwrap_or("CASH")
        .trim()
        .to_uppercase();

    let mut tx = state.db.begin().await?;

    let row = sqlx::query(
        r#"SELECT "customerId", "totalAmount", "paidAmount", "remainingAmount", status FROM customer_debts WHERE id = $1 FOR UPDATE"#,
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Data kasbon tidak ditemukan".to_string()))?;

    let status: String = row.get("status");
    if status == "PAID" {
        return Err(AppError::BadRequest("Kasbon ini sudah lunas".to_string()));
    }

    let remaining: Decimal = row.get("remainingAmount");
    let paid_prev: Decimal = row.get("paidAmount");

    if payload.amount > remaining {
        return Err(AppError::BadRequest(format!(
            "Nominal bayar (Rp {}) melebihi sisa kasbon (Rp {})",
            payload.amount, remaining
        )));
    }

    let new_paid = paid_prev + payload.amount;
    let new_remaining = remaining - payload.amount;
    let new_status = if new_remaining <= Decimal::ZERO { "PAID" } else { "PARTIAL" };

    sqlx::query(
        r#"
        INSERT INTO debt_payments ("debtId", "userId", amount, method, notes, "paidAt")
        VALUES ($1, $2, $3, $4, $5, NOW())
        "#,
    )
    .bind(id)
    .bind(auth.id)
    .bind(payload.amount)
    .bind(&method)
    .bind(payload.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        UPDATE customer_debts
        SET "paidAmount" = $1, "remainingAmount" = $2, status = $3, "updatedAt" = NOW()
        WHERE id = $4
        "#,
    )
    .bind(new_paid)
    .bind(new_remaining)
    .bind(new_status)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    // If paid in CASH and there's an OPEN cash session, record CASH_IN movement automatically so drawer balances!
    if method == "CASH" {
        let open_session: Option<i32> = sqlx::query_scalar(
            r#"SELECT id FROM cash_sessions WHERE status = 'OPEN' ORDER BY CASE WHEN "userId" = $1 THEN 0 ELSE 1 END, "openedAt" DESC LIMIT 1"#,
        )
        .bind(auth.id)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(sess_id) = open_session {
            let cust_id: i32 = row.get("customerId");
            let cust_name: String = sqlx::query_scalar(r#"SELECT name FROM customers WHERE id = $1"#)
                .bind(cust_id)
                .fetch_optional(&mut *tx)
                .await?
                .unwrap_or_else(|| "Pelanggan".to_string());
            let _ = sqlx::query(
                r#"INSERT INTO cash_movements ("sessionId", type, amount, reason) VALUES ($1, 'CASH_IN'::"CashMovementType", $2, $3)"#,
            )
            .bind(sess_id)
            .bind(payload.amount)
            .bind(format!("Bayar kasbon #{} - {}", id, cust_name))
            .execute(&mut *tx)
            .await;
        }
    }

    sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'UPDATE', 'CustomerDebt', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(json!({ "paid": payload.amount, "remaining": new_remaining, "status": new_status, "method": method }).to_string())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(json!({
        "id": id,
        "paidAmount": new_paid,
        "remainingAmount": new_remaining,
        "status": new_status,
        "message": if new_status == "PAID" {
            "Kasbon telah LUNAS!"
        } else {
            "Pembayaran cicilan kasbon berhasil dicatat"
        }
    })))
}

pub async fn update_customer_credit_limit(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(customer_id): Path<i32>,
    Json(payload): Json<UpdateCreditLimitPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["customer.manage"])?;

    if payload.credit_limit < Decimal::ZERO {
        return Err(AppError::BadRequest("Limit kasbon tidak boleh negatif".to_string()));
    }

    let res = sqlx::query(r#"UPDATE customers SET "creditLimit" = $1, "updatedAt" = NOW() WHERE id = $2"#)
        .bind(payload.credit_limit)
        .bind(customer_id)
        .execute(&state.db)
        .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Pelanggan tidak ditemukan".to_string()));
    }

    Ok(Json(json!({
        "customerId": customer_id,
        "creditLimit": payload.credit_limit,
        "message": "Limit kasbon pelanggan berhasil diperbarui"
    })))
}
