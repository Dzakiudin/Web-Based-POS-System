use crate::{
    error::AppError,
    middleware::auth::AuthUser,
    models::CreateStockMovementRequest,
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
pub struct ExpiringQuery {
    pub days: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateBatchPayload {
    pub product_id: i32,
    pub batch_number: Option<String>,
    pub quantity: i32,
    pub expiry_date: String,
    pub cost_price: Option<Decimal>,
    pub notes: Option<String>,
    pub add_to_stock: Option<bool>,
}

pub async fn get_stock_movements(
    State(state): State<SharedState>,
    auth: AuthUser,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.view", "stock.in_out", "stock.opname", "report.view"])?;
    let rows = sqlx::query(
        r#"
        SELECT sm.id, sm."productId", sm.type::text, sm.quantity, sm.reason, sm.reference, sm."createdAt",
               json_build_object('name', p.name, 'sku', p.sku) as product,
               CASE WHEN u.id IS NOT NULL THEN json_build_object('name', u.name) ELSE NULL END as "user"
        FROM stock_movements sm
        JOIN products p ON sm."productId" = p.id
        LEFT JOIN users u ON sm."userId" = u.id
        ORDER BY sm."createdAt" DESC
        LIMIT 100
        "#
    )
    .fetch_all(&state.db)
    .await?;

    let mut list = Vec::new();
    for r in rows {
        list.push(json!({
            "id": r.get::<i32, _>("id"),
            "productId": r.get::<i32, _>("productId"),
            "type": r.get::<String, _>("type"),
            "quantity": r.get::<i32, _>("quantity"),
            "reason": r.get::<Option<String>, _>("reason"),
            "reference": r.get::<Option<String>, _>("reference"),
            "createdAt": r.get::<chrono::NaiveDateTime, _>("createdAt"),
            "product": r.get::<Value, _>("product"),
            "user": r.get::<Option<Value>, _>("user")
        }));
    }

    Ok(Json(json!(list)))
}

pub async fn get_low_stock_products(
    State(state): State<SharedState>,
    auth: AuthUser,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&[
        "stock.view",
        "stock.in_out",
        "stock.opname",
        "product.view",
        "product.crud",
        "transaction.create",
        "report.view",
    ])?;
    let rows = sqlx::query(
        r#"
        SELECT p.id, p.name, p.sku, p.price, p.stock, p."minStock", p.image,
               CASE WHEN c.id IS NOT NULL THEN json_build_object('name', c.name) ELSE NULL END as category
        FROM products p
        LEFT JOIN categories c ON p."categoryId" = c.id
        WHERE p."isActive" = true AND p.stock <= p."minStock"
        ORDER BY p.stock ASC
        "#
    )
    .fetch_all(&state.db)
    .await?;

    let mut list = Vec::new();
    for r in rows {
        list.push(json!({
            "id": r.get::<i32, _>("id"),
            "name": r.get::<String, _>("name"),
            "sku": r.get::<Option<String>, _>("sku"),
            "price": r.get::<Decimal, _>("price"),
            "stock": r.get::<i32, _>("stock"),
            "minStock": r.get::<i32, _>("minStock"),
            "image": r.get::<Option<String>, _>("image"),
            "category": r.get::<Option<Value>, _>("category")
        }));
    }

    Ok(Json(json!(list)))
}

pub async fn create_stock_movement(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<CreateStockMovementRequest>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.in_out", "stock.opname"])?;

    let mut tx = state.db.begin().await?;

    // Calculate stock delta
    let delta = match payload.movement_type.as_str() {
        "IN" => payload.quantity,
        "OUT" => -payload.quantity,
        "ADJUSTMENT" => {
            // Get current stock
            let current_stock = sqlx::query_scalar!(
                "SELECT stock FROM products WHERE id = $1",
                payload.product_id
            )
            .fetch_one(&mut *tx)
            .await?;
            payload.quantity - current_stock
        }
        _ => payload.quantity,
    };

    // Update product stock (guard against negative stock on OUT)
    let updated_row = sqlx::query(
        r#"
        UPDATE products
        SET stock = stock + $1, "updatedAt" = NOW()
        WHERE id = $2 AND (stock + $1) >= 0
        RETURNING name, stock
        "#,
    )
    .bind(delta)
    .bind(payload.product_id)
    .fetch_optional(&mut *tx)
    .await?;

    let updated_row = match updated_row {
        Some(r) => r,
        None => {
            return Err(AppError::BadRequest(
                "Produk tidak ditemukan atau stok tidak mencukupi (tidak boleh minus)".to_string(),
            ));
        }
    };

    let product_name: String = updated_row.get("name");
    let new_stock: i32 = updated_row.get("stock");

    // Insert stock movement record
    let row = sqlx::query(
        r#"
        INSERT INTO stock_movements ("productId", type, quantity, reason, reference, "userId")
        VALUES ($1, $2::"StockMovementType", $3, $4, $5, $6)
        RETURNING id
        "#,
    )
    .bind(payload.product_id)
    .bind(&payload.movement_type)
    .bind(payload.quantity)
    .bind(&payload.reason)
    .bind(&payload.reference)
    .bind(auth.id)
    .fetch_one(&mut *tx)
    .await?;

    let movement_id: i32 = row.get("id");

    // Optional batch expiry tracking on stock IN
    if payload.movement_type == "IN" {
        if let Some(exp_str) = payload
            .expiry_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Ok(exp_date) = NaiveDate::parse_from_str(exp_str, "%Y-%m-%d") {
                let batch_code = payload
                    .batch_number
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| format!("B-{}", chrono::Local::now().format("%Y%m%d")));

                let _ = sqlx::query(
                    r#"
                    INSERT INTO product_batches ("productId", "batchNumber", quantity, "remainingQuantity", "expiryDate", notes)
                    VALUES ($1, $2, $3, $3, $4, $5)
                    "#,
                )
                .bind(payload.product_id)
                .bind(&batch_code)
                .bind(payload.quantity)
                .bind(exp_date)
                .bind(payload.reason.as_deref())
                .execute(&mut *tx)
                .await;
            }
        }
    }

    // Audit log for stock adjustment
    sqlx::query(
        r#"
        INSERT INTO audit_logs ("userId", action, entity, "entityId", details)
        VALUES ($1, 'UPDATE', 'Product', $2, $3)
        "#,
    )
    .bind(auth.id)
    .bind(payload.product_id)
    .bind(
        json!({
            "name": product_name,
            "type": payload.movement_type,
            "quantity": payload.quantity,
            "stock": new_stock,
            "reason": payload.reason.unwrap_or_default()
        })
        .to_string(),
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(json!({
        "id": movement_id,
        "newStock": new_stock,
        "message": "Stock updated successfully"
    })))
}

pub async fn get_product_batches(
    State(state): State<SharedState>,
    auth: AuthUser,
    Query(query): Query<ExpiringQuery>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&[
        "stock.view",
        "stock.in_out",
        "stock.opname",
        "product.view",
        "product.crud",
        "transaction.create",
        "report.view",
    ])?;
    let days_filter = query.days;
    let today = chrono::Local::now().date_naive();

    let rows = sqlx::query(
        r#"
        SELECT b.id, b."productId", b."batchNumber", b.quantity, b."remainingQuantity",
               b."expiryDate", b."costPrice", b.notes, b."createdAt",
               p.name as product_name, p.sku as product_sku, p.price as product_price, p.stock as product_stock,
               c.name as category_name,
               s.name as supplier_name
        FROM product_batches b
        JOIN products p ON p.id = b."productId"
        LEFT JOIN categories c ON c.id = p."categoryId"
        LEFT JOIN suppliers s ON s.id = b."supplierId"
        WHERE b."remainingQuantity" > 0
          AND ($1::bigint IS NULL OR b."expiryDate" <= (CURRENT_DATE + ($1::bigint * INTERVAL '1 day'))::date)
        ORDER BY b."expiryDate" ASC, b.id ASC
        LIMIT 200
        "#,
    )
    .bind(days_filter)
    .fetch_all(&state.db)
    .await?;

    let mut expired_count = 0;
    let mut critical_count = 0;
    let mut warning_count = 0;
    let mut list = Vec::with_capacity(rows.len());

    for r in rows {
        let exp: NaiveDate = r.get("expiryDate");
        let days_left = (exp - today).num_days();
        let severity = if days_left < 0 {
            expired_count += 1;
            "EXPIRED"
        } else if days_left <= 7 {
            critical_count += 1;
            "CRITICAL"
        } else if days_left <= 30 {
            warning_count += 1;
            "WARNING"
        } else {
            "SAFE"
        };

        list.push(json!({
            "id": r.get::<i32, _>("id"),
            "productId": r.get::<i32, _>("productId"),
            "batchNumber": r.get::<Option<String>, _>("batchNumber"),
            "quantity": r.get::<i32, _>("quantity"),
            "remainingQuantity": r.get::<i32, _>("remainingQuantity"),
            "expiryDate": exp,
            "daysLeft": days_left,
            "severity": severity,
            "costPrice": r.get::<Option<Decimal>, _>("costPrice"),
            "notes": r.get::<Option<String>, _>("notes"),
            "supplierName": r.get::<Option<String>, _>("supplier_name"),
            "product": {
                "name": r.get::<String, _>("product_name"),
                "sku": r.get::<Option<String>, _>("product_sku"),
                "price": r.get::<Decimal, _>("product_price"),
                "stock": r.get::<i32, _>("product_stock"),
                "category": r.get::<Option<String>, _>("category_name"),
            }
        }));
    }

    Ok(Json(json!({
        "summary": {
            "expiredCount": expired_count,
            "criticalCount": critical_count,
            "warningCount": warning_count,
            "totalBatches": list.len(),
        },
        "batches": list,
    })))
}

pub async fn create_product_batch(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<CreateBatchPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.in_out", "stock.opname", "product.crud"])?;

    if payload.quantity <= 0 {
        return Err(AppError::BadRequest("Jumlah batch harus lebih dari 0".to_string()));
    }

    let exp_date = NaiveDate::parse_from_str(payload.expiry_date.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::BadRequest("Format tanggal kadaluarsa harus YYYY-MM-DD".to_string()))?;

    let batch_code = payload
        .batch_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("BATCH-{}", chrono::Local::now().format("%Y%m%d")));

    let mut tx = state.db.begin().await?;

    let batch_id: i32 = sqlx::query_scalar(
        r#"
        INSERT INTO product_batches ("productId", "batchNumber", quantity, "remainingQuantity", "expiryDate", "costPrice", notes)
        VALUES ($1, $2, $3, $3, $4, $5, $6)
        RETURNING id
        "#,
    )
    .bind(payload.product_id)
    .bind(&batch_code)
    .bind(payload.quantity)
    .bind(exp_date)
    .bind(payload.cost_price)
    .bind(payload.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .fetch_one(&mut *tx)
    .await?;

    if payload.add_to_stock.unwrap_or(false) {
        sqlx::query(r#"UPDATE products SET stock = stock + $1, "updatedAt" = NOW() WHERE id = $2"#)
            .bind(payload.quantity)
            .bind(payload.product_id)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            r#"
            INSERT INTO stock_movements ("productId", type, quantity, reason, reference, "userId")
            VALUES ($1, 'IN'::"StockMovementType", $2, $3, $4, $5)
            "#,
        )
        .bind(payload.product_id)
        .bind(payload.quantity)
        .bind(format!("Batch masuk {} (Exp: {})", batch_code, exp_date))
        .bind(&batch_code)
        .bind(auth.id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    Ok(Json(json!({
        "id": batch_id,
        "message": "Batch kedaluwarsa berhasil ditambahkan"
    })))
}

pub async fn delete_product_batch(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.in_out", "stock.opname", "product.crud"])?;

    let res = sqlx::query("DELETE FROM product_batches WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Batch tidak ditemukan".to_string()));
    }

    Ok(Json(json!({ "message": "Batch berhasil dihapus" })))
}
