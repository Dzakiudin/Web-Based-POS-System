use crate::{
    error::AppError,
    middleware::auth::AuthUser,
    state::SharedState,
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseFilterQuery {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub category: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateExpensePayload {
    pub category: String,
    pub description: String,
    pub amount: Decimal,
    pub expense_date: Option<String>,
    pub payment_method: Option<String>,
    pub notes: Option<String>,
}

fn resolve_date_range(start_str: Option<String>, end_str: Option<String>) -> (NaiveDate, NaiveDate) {
    let today = chrono::Local::now().date_naive();
    let first_of_month = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);
    let start = start_str
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .unwrap_or(first_of_month);
    let end = end_str
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .unwrap_or(today);
    (start, end)
}

pub async fn get_expenses(
    State(state): State<SharedState>,
    auth: AuthUser,
    Query(query): Query<ExpenseFilterQuery>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["report.view", "cash.reconcile"])?;

    let (start_date, end_date) = resolve_date_range(query.start_date, query.end_date);
    let cat_filter = query.category.filter(|s| !s.trim().is_empty());

    let rows = sqlx::query(
        r#"
        SELECT e.id, e.category, e.description, e.amount, e."expenseDate", e."paymentMethod", e.notes, e."createdAt",
               u.name as user_name
        FROM expenses e
        LEFT JOIN users u ON u.id = e."userId"
        WHERE e."expenseDate" >= $1 AND e."expenseDate" <= $2
          AND ($3::text IS NULL OR e.category = $3)
        ORDER BY e."expenseDate" DESC, e.id DESC
        LIMIT 300
        "#,
    )
    .bind(start_date)
    .bind(end_date)
    .bind(cat_filter)
    .fetch_all(&state.db)
    .await?;

    let mut total_expenses = Decimal::ZERO;
    let mut by_category: std::collections::HashMap<String, Decimal> = std::collections::HashMap::new();
    let mut list = Vec::with_capacity(rows.len());

    for r in rows {
        let amt: Decimal = r.get("amount");
        let cat: String = r.get("category");
        total_expenses += amt;
        *by_category.entry(cat.clone()).or_insert(Decimal::ZERO) += amt;

        list.push(json!({
            "id": r.get::<i32, _>("id"),
            "category": cat,
            "description": r.get::<String, _>("description"),
            "amount": amt,
            "expenseDate": r.get::<NaiveDate, _>("expenseDate"),
            "paymentMethod": r.get::<String, _>("paymentMethod"),
            "notes": r.get::<Option<String>, _>("notes"),
            "createdAt": r.get::<chrono::NaiveDateTime, _>("createdAt"),
            "user": r.get::<Option<String>, _>("user_name").map(|n| json!({ "name": n })),
        }));
    }

    let breakdown: Vec<Value> = by_category
        .into_iter()
        .map(|(cat, amt)| json!({ "category": cat, "amount": amt }))
        .collect();

    Ok(Json(json!({
        "startDate": start_date.to_string(),
        "endDate": end_date.to_string(),
        "totalExpenses": total_expenses,
        "byCategory": breakdown,
        "expenses": list,
    })))
}

pub async fn create_expense(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<CreateExpensePayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["report.view", "cash.reconcile"])?;

    let desc = payload.description.trim();
    if desc.is_empty() || desc.len() > 200 {
        return Err(AppError::BadRequest(
            "Deskripsi pengeluaran wajib diisi (maks 200 karakter)".to_string(),
        ));
    }
    if payload.amount <= Decimal::ZERO {
        return Err(AppError::BadRequest("Nominal pengeluaran harus lebih dari Rp 0".to_string()));
    }

    let category = match payload.category.trim().to_uppercase().as_str() {
        "LISTRIK_AIR" | "GAJI" | "SEWA" | "PERLENGKAPAN" | "TRANSPORT" | "MARKETING" | "PERAWATAN" | "LAINNYA" => {
            payload.category.trim().to_uppercase()
        }
        _ => "LAINNYA".to_string(),
    };

    let expense_date = payload
        .expense_date
        .as_deref()
        .and_then(|s| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .unwrap_or_else(|| chrono::Local::now().date_naive());

    let payment_method = payload
        .payment_method
        .as_deref()
        .unwrap_or("CASH")
        .trim()
        .to_uppercase();

    let id: i32 = sqlx::query_scalar(
        r#"
        INSERT INTO expenses (category, description, amount, "expenseDate", "paymentMethod", "userId", notes, "createdAt")
        VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
        RETURNING id
        "#,
    )
    .bind(&category)
    .bind(desc)
    .bind(payload.amount)
    .bind(expense_date)
    .bind(&payment_method)
    .bind(auth.id)
    .bind(payload.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .fetch_one(&state.db)
    .await?;

    let _ = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'CREATE', 'Expense', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(json!({ "category": category, "description": desc, "amount": payload.amount }).to_string())
    .execute(&state.db)
    .await;

    Ok(Json(json!({
        "id": id,
        "message": "Pengeluaran operasional berhasil dicatat"
    })))
}

pub async fn delete_expense(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["report.view", "cash.reconcile"])?;

    let deleted = sqlx::query(
        r#"DELETE FROM expenses WHERE id = $1 RETURNING category, description, amount"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Data pengeluaran tidak ditemukan".to_string()))?;

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'DELETE', 'Expense', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(
        json!({
            "category": deleted.get::<String, _>("category"),
            "description": deleted.get::<String, _>("description"),
            "amount": deleted.get::<Decimal, _>("amount"),
        })
        .to_string(),
    )
    .execute(&state.db)
    .await
    {
        tracing::warn!("Failed to write audit log for delete_expense: {:?}", e);
    }

    Ok(Json(json!({ "message": "Pengeluaran berhasil dihapus" })))
}

/// Complete Profit & Loss (Laba Rugi) statement for date range
pub async fn get_pnl_report(
    State(state): State<SharedState>,
    auth: AuthUser,
    Query(query): Query<ExpenseFilterQuery>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["report.view"])?;

    let (start_date, end_date) = resolve_date_range(query.start_date, query.end_date);
    let start_ts = start_date.and_hms_opt(0, 0, 0).unwrap();
    let end_exclusive_ts = (end_date + chrono::Duration::days(1)).and_hms_opt(0, 0, 0).unwrap();

    let sales_row = sqlx::query(
        r#"
        SELECT COALESCE(SUM(s."totalPrice"), 0) as gross_sales,
               COALESCE(SUM(s."discountAmount"), 0) as total_discounts,
               COALESCE(SUM(s."finalPrice"), 0) as net_revenue,
               COUNT(s.id) as tx_count,
               COALESCE(SUM(COALESCE(cost_sub.total_cost, 0)), 0) as total_cogs
        FROM sales s
        LEFT JOIN (
            SELECT sd."saleId", SUM(COALESCE(sd."costPrice", p."costPrice", 0) * sd.quantity) as total_cost
            FROM sale_details sd
            JOIN products p ON sd."productId" = p.id
            GROUP BY sd."saleId"
        ) cost_sub ON s.id = cost_sub."saleId"
        WHERE s.date >= $1 AND s.date < $2 AND s.status = 'COMPLETED'
        "#,
    )
    .bind(start_ts)
    .bind(end_exclusive_ts)
    .fetch_one(&state.db)
    .await?;

    let gross_sales: Decimal = sales_row.get("gross_sales");
    let total_discounts: Decimal = sales_row.get("total_discounts");
    let net_revenue: Decimal = sales_row.get("net_revenue");
    let tx_count: i64 = sales_row.get("tx_count");
    let total_cogs: Decimal = sales_row.get("total_cogs");

    let expense_rows = sqlx::query(
        r#"
        SELECT category, COALESCE(SUM(amount), 0) as total
        FROM expenses
        WHERE "expenseDate" >= $1 AND "expenseDate" <= $2
        GROUP BY category
        ORDER BY total DESC
        "#,
    )
    .bind(start_date)
    .bind(end_date)
    .fetch_all(&state.db)
    .await?;

    let mut total_opex = Decimal::ZERO;
    let mut opex_breakdown = Vec::new();
    for er in expense_rows {
        let amt: Decimal = er.get("total");
        total_opex += amt;
        opex_breakdown.push(json!({
            "category": er.get::<String, _>("category"),
            "amount": amt,
        }));
    }

    let gross_profit = net_revenue - total_cogs;
    let net_profit = gross_profit - total_opex;

    let rev_f: f64 = net_revenue.to_string().parse().unwrap_or(0.0);
    let gp_f: f64 = gross_profit.to_string().parse().unwrap_or(0.0);
    let np_f: f64 = net_profit.to_string().parse().unwrap_or(0.0);
    let gross_margin = if rev_f > 0.0 { (gp_f / rev_f) * 100.0 } else { 0.0 };
    let net_margin = if rev_f > 0.0 { (np_f / rev_f) * 100.0 } else { 0.0 };

    Ok(Json(json!({
        "startDate": start_date.to_string(),
        "endDate": end_date.to_string(),
        "transactions": tx_count,
        "grossSales": gross_sales,
        "totalDiscounts": total_discounts,
        "netRevenue": net_revenue,
        "cogs": total_cogs,
        "grossProfit": gross_profit,
        "grossMarginPercent": (gross_margin * 10.0).round() / 10.0,
        "totalExpenses": total_opex,
        "expenseBreakdown": opex_breakdown,
        "netProfit": net_profit,
        "netMarginPercent": (net_margin * 10.0).round() / 10.0,
    })))
}
