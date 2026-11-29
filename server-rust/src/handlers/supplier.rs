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
use rand::Rng;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierPayload {
    pub name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub notes: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseOrderItemInput {
    pub product_id: i32,
    pub quantity: i32,
    pub unit_cost: Decimal,
    pub expiry_date: Option<String>,
    pub batch_number: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePurchaseOrderPayload {
    pub supplier_id: i32,
    pub notes: Option<String>,
    pub receive_immediately: Option<bool>,
    pub items: Vec<PurchaseOrderItemInput>,
}

#[derive(Debug, Deserialize)]
pub struct PoFilterQuery {
    pub status: Option<String>,
}

fn generate_po_number() -> String {
    let now = chrono::Local::now();
    let date_str = now.format("%Y%m%d").to_string();
    let mut rng = rand::thread_rng();
    let rand_num: u32 = rng.gen_range(1000..9999);
    format!("PO-{}-{}", date_str, rand_num)
}

pub async fn get_suppliers(
    State(state): State<SharedState>,
    auth: AuthUser,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.view", "stock.in_out", "product.crud", "report.view"])?;

    let rows = sqlx::query(
        r#"
        SELECT s.id, s.name, s.phone, s.email, s.address, s.notes, s."isActive", s."createdAt",
               COUNT(po.id) as po_count,
               COALESCE(SUM(CASE WHEN po.status = 'RECEIVED' THEN po."totalAmount" ELSE 0 END), 0) as total_purchased
        FROM suppliers s
        LEFT JOIN purchase_orders po ON po."supplierId" = s.id
        WHERE s."isActive" = true
        GROUP BY s.id
        ORDER BY s.name ASC
        "#,
    )
    .fetch_all(&state.db)
    .await?;

    let list: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get::<i32, _>("id"),
                "name": r.get::<String, _>("name"),
                "phone": r.get::<Option<String>, _>("phone"),
                "email": r.get::<Option<String>, _>("email"),
                "address": r.get::<Option<String>, _>("address"),
                "notes": r.get::<Option<String>, _>("notes"),
                "isActive": r.get::<bool, _>("isActive"),
                "createdAt": r.get::<chrono::NaiveDateTime, _>("createdAt"),
                "poCount": r.get::<i64, _>("po_count"),
                "totalPurchased": r.get::<Decimal, _>("total_purchased"),
            })
        })
        .collect();

    Ok(Json(json!(list)))
}

pub async fn create_supplier(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<SupplierPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.in_out", "product.crud"])?;

    let name = payload.name.trim();
    if name.is_empty() || name.len() > 120 {
        return Err(AppError::BadRequest(
            "Nama supplier wajib diisi (maks 120 karakter)".to_string(),
        ));
    }

    let row = sqlx::query(
        r#"
        INSERT INTO suppliers (name, phone, email, address, notes, "isActive", "createdAt", "updatedAt")
        VALUES ($1, $2, $3, $4, $5, true, NOW(), NOW())
        RETURNING id, name, phone, email, address, notes, "isActive", "createdAt"
        "#,
    )
    .bind(name)
    .bind(payload.phone.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
    .bind(payload.email.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
    .bind(payload.address.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
    .bind(payload.notes.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
    .fetch_one(&state.db)
    .await?;

    let id: i32 = row.get("id");

    let _ = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'CREATE', 'Supplier', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(json!({ "name": name }).to_string())
    .execute(&state.db)
    .await;

    Ok(Json(json!({
        "id": id,
        "name": row.get::<String, _>("name"),
        "phone": row.get::<Option<String>, _>("phone"),
        "email": row.get::<Option<String>, _>("email"),
        "address": row.get::<Option<String>, _>("address"),
        "notes": row.get::<Option<String>, _>("notes"),
        "isActive": row.get::<bool, _>("isActive"),
        "createdAt": row.get::<chrono::NaiveDateTime, _>("createdAt"),
    })))
}

pub async fn update_supplier(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
    Json(payload): Json<SupplierPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.in_out", "product.crud"])?;

    let name = payload.name.trim();
    if name.is_empty() || name.len() > 120 {
        return Err(AppError::BadRequest(
            "Nama supplier wajib diisi (maks 120 karakter)".to_string(),
        ));
    }

    let row = sqlx::query(
        r#"
        UPDATE suppliers
        SET name = $1, phone = $2, email = $3, address = $4, notes = $5,
            "isActive" = COALESCE($6, "isActive"), "updatedAt" = NOW()
        WHERE id = $7
        RETURNING id, name, phone, email, address, notes, "isActive"
        "#,
    )
    .bind(name)
    .bind(payload.phone.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
    .bind(payload.email.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
    .bind(payload.address.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
    .bind(payload.notes.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
    .bind(payload.is_active)
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Supplier tidak ditemukan".to_string()))?;

    Ok(Json(json!({
        "id": row.get::<i32, _>("id"),
        "name": row.get::<String, _>("name"),
        "phone": row.get::<Option<String>, _>("phone"),
        "email": row.get::<Option<String>, _>("email"),
        "address": row.get::<Option<String>, _>("address"),
        "notes": row.get::<Option<String>, _>("notes"),
        "isActive": row.get::<bool, _>("isActive"),
    })))
}

pub async fn delete_supplier(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.in_out", "product.crud"])?;

    let deleted_name: Option<String> = sqlx::query_scalar(
        r#"UPDATE suppliers SET "isActive" = false, "updatedAt" = NOW() WHERE id = $1 RETURNING name"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;

    let Some(name) = deleted_name else {
        return Err(AppError::NotFound("Supplier tidak ditemukan".to_string()));
    };

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'DELETE', 'Supplier', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(json!({ "name": name, "status": "DEACTIVATED" }).to_string())
    .execute(&state.db)
    .await
    {
        tracing::warn!("Failed to write audit log for delete_supplier: {:?}", e);
    }

    Ok(Json(json!({ "message": "Supplier dinonaktifkan" })))
}

pub async fn get_purchase_orders(
    State(state): State<SharedState>,
    auth: AuthUser,
    Query(query): Query<PoFilterQuery>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.view", "stock.in_out", "product.crud", "report.view"])?;

    let status_filter = query.status.filter(|s| !s.trim().is_empty());

    let rows = sqlx::query(
        r#"
        SELECT po.id, po."poNumber", po."supplierId", po."userId", po.status, po."totalAmount",
               po.notes, po."receivedAt", po."createdAt",
               s.name as supplier_name, s.phone as supplier_phone,
               u.name as user_name,
               COALESCE(
                   json_agg(
                       json_build_object(
                           'id', poi.id,
                           'productId', poi."productId",
                           'productName', p.name,
                           'sku', p.sku,
                           'quantity', poi.quantity,
                           'unitCost', poi."unitCost",
                           'subtotal', poi.subtotal,
                           'expiryDate', poi."expiryDate",
                           'batchNumber', poi."batchNumber"
                       ) ORDER BY poi.id ASC
                   ) FILTER (WHERE poi.id IS NOT NULL),
                   '[]'::json
               ) as items
        FROM purchase_orders po
        JOIN suppliers s ON s.id = po."supplierId"
        LEFT JOIN users u ON u.id = po."userId"
        LEFT JOIN purchase_order_items poi ON poi."purchaseOrderId" = po.id
        LEFT JOIN products p ON p.id = poi."productId"
        WHERE ($1::text IS NULL OR po.status = $1)
        GROUP BY po.id, s.id, u.id
        ORDER BY po."createdAt" DESC
        LIMIT 100
        "#,
    )
    .bind(status_filter)
    .fetch_all(&state.db)
    .await?;

    let list: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get::<i32, _>("id"),
                "poNumber": r.get::<String, _>("poNumber"),
                "supplierId": r.get::<i32, _>("supplierId"),
                "supplier": {
                    "name": r.get::<String, _>("supplier_name"),
                    "phone": r.get::<Option<String>, _>("supplier_phone"),
                },
                "user": r.get::<Option<String>, _>("user_name").map(|n| json!({ "name": n })),
                "status": r.get::<String, _>("status"),
                "totalAmount": r.get::<Decimal, _>("totalAmount"),
                "notes": r.get::<Option<String>, _>("notes"),
                "receivedAt": r.get::<Option<chrono::NaiveDateTime>, _>("receivedAt"),
                "createdAt": r.get::<chrono::NaiveDateTime, _>("createdAt"),
                "items": r.get::<Value, _>("items"),
            })
        })
        .collect();

    Ok(Json(json!(list)))
}

async fn apply_receive_po_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    po_id: i32,
    po_number: &str,
    supplier_id: i32,
    user_id: i32,
) -> Result<(), AppError> {
    let items = sqlx::query(
        r#"
        SELECT "productId", quantity, "unitCost", "expiryDate", "batchNumber"
        FROM purchase_order_items
        WHERE "purchaseOrderId" = $1
        "#,
    )
    .bind(po_id)
    .fetch_all(&mut **tx)
    .await?;

    for it in items {
        let product_id: i32 = it.get("productId");
        let qty: i32 = it.get("quantity");
        let unit_cost: Decimal = it.get("unitCost");
        let expiry_date: Option<NaiveDate> = it.get("expiryDate");
        let batch_number: Option<String> = it.get("batchNumber");

        // Weighted Average Cost (Moving Average HPP) calculation
        let prod_row = sqlx::query(
            r#"SELECT stock, COALESCE("costPrice", 0) as cost_price FROM products WHERE id = $1 FOR UPDATE"#,
        )
        .bind(product_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Produk ID {} tidak ditemukan", product_id)))?;

        let old_stock: i32 = prod_row.get("stock");
        let old_cost: Decimal = prod_row.get("cost_price");
        let new_stock = old_stock + qty;

        let new_cost = if old_stock <= 0 || old_cost <= Decimal::ZERO {
            unit_cost
        } else if new_stock > 0 {
            let total_val = (Decimal::from(old_stock) * old_cost) + (Decimal::from(qty) * unit_cost);
            (total_val / Decimal::from(new_stock)).round_dp(2)
        } else {
            unit_cost
        };

        sqlx::query(
            r#"
            UPDATE products
            SET stock = stock + $1, "costPrice" = $2, "updatedAt" = NOW()
            WHERE id = $3
            "#,
        )
        .bind(qty)
        .bind(new_cost)
        .bind(product_id)
        .execute(&mut **tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO stock_movements ("productId", type, quantity, reason, reference, "userId")
            VALUES ($1, 'IN'::"StockMovementType", $2, $3, $4, $5)
            "#,
        )
        .bind(product_id)
        .bind(qty)
        .bind(format!("Penerimaan PO {} (HPP baru: Rp {})", po_number, new_cost))
        .bind(po_number)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;

        if let Some(exp) = expiry_date {
            let batch_code = batch_number.unwrap_or_else(|| po_number.to_string());
            sqlx::query(
                r#"
                INSERT INTO product_batches ("productId", "batchNumber", quantity, "remainingQuantity", "expiryDate", "costPrice", "supplierId", notes)
                VALUES ($1, $2, $3, $3, $4, $5, $6, $7)
                "#,
            )
            .bind(product_id)
            .bind(batch_code)
            .bind(qty)
            .bind(exp)
            .bind(unit_cost)
            .bind(supplier_id)
            .bind(format!("Dari {}", po_number))
            .execute(&mut **tx)
            .await?;
        }
    }

    sqlx::query(
        r#"UPDATE purchase_orders SET status = 'RECEIVED', "receivedAt" = NOW() WHERE id = $1"#,
    )
    .bind(po_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

pub async fn create_purchase_order(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<CreatePurchaseOrderPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.in_out", "product.crud"])?;

    if payload.items.is_empty() {
        return Err(AppError::BadRequest(
            "Daftar item kulakan (PO) tidak boleh kosong".to_string(),
        ));
    }

    let supplier_exists: Option<i32> =
        sqlx::query_scalar(r#"SELECT id FROM suppliers WHERE id = $1 AND "isActive" = true"#)
            .bind(payload.supplier_id)
            .fetch_optional(&state.db)
            .await?;
    if supplier_exists.is_none() {
        return Err(AppError::BadRequest("Supplier tidak ditemukan atau nonaktif".to_string()));
    }

    let mut total_amount = Decimal::ZERO;
    let mut parsed_items = Vec::with_capacity(payload.items.len());
    for item in payload.items {
        if item.quantity <= 0 || item.quantity > 100_000 {
            return Err(AppError::BadRequest("Jumlah qty item PO harus > 0".to_string()));
        }
        if item.unit_cost < Decimal::ZERO {
            return Err(AppError::BadRequest("Harga beli (HPP) tidak boleh negatif".to_string()));
        }
        let exp = match item.expiry_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => Some(
                NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| {
                    AppError::BadRequest(format!("Format tanggal kadaluarsa '{}' harus YYYY-MM-DD", s))
                })?,
            ),
            None => None,
        };
        let subtotal = item.unit_cost * Decimal::from(item.quantity);
        total_amount += subtotal;
        parsed_items.push((item.product_id, item.quantity, item.unit_cost, subtotal, exp, item.batch_number));
    }

    let po_number = generate_po_number();
    let receive_now = payload.receive_immediately.unwrap_or(false);

    let mut tx = state.db.begin().await?;

    let po_id: i32 = sqlx::query_scalar(
        r#"
        INSERT INTO purchase_orders ("poNumber", "supplierId", "userId", status, "totalAmount", notes, "createdAt")
        VALUES ($1, $2, $3, 'ORDERED', $4, $5, NOW())
        RETURNING id
        "#,
    )
    .bind(&po_number)
    .bind(payload.supplier_id)
    .bind(auth.id)
    .bind(total_amount)
    .bind(payload.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .fetch_one(&mut *tx)
    .await?;

    for (product_id, qty, unit_cost, subtotal, exp, batch_number) in parsed_items {
        sqlx::query(
            r#"
            INSERT INTO purchase_order_items ("purchaseOrderId", "productId", quantity, "unitCost", subtotal, "expiryDate", "batchNumber")
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
        )
        .bind(po_id)
        .bind(product_id)
        .bind(qty)
        .bind(unit_cost)
        .bind(subtotal)
        .bind(exp)
        .bind(batch_number.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
        .execute(&mut *tx)
        .await?;
    }

    if receive_now {
        apply_receive_po_tx(&mut tx, po_id, &po_number, payload.supplier_id, auth.id).await?;
    }

    sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'CREATE', 'PurchaseOrder', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(po_id)
    .bind(json!({ "poNumber": po_number, "totalAmount": total_amount, "receivedImmediately": receive_now }).to_string())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(json!({
        "id": po_id,
        "poNumber": po_number,
        "status": if receive_now { "RECEIVED" } else { "ORDERED" },
        "totalAmount": total_amount,
        "message": if receive_now {
            "Purchase Order dibuat & stok + HPP rata-rata berhasil diterima"
        } else {
            "Purchase Order berhasil dibuat"
        }
    })))
}

pub async fn receive_purchase_order(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.in_out", "product.crud"])?;

    let mut tx = state.db.begin().await?;

    let po = sqlx::query(
        r#"SELECT id, "poNumber", "supplierId", status FROM purchase_orders WHERE id = $1 FOR UPDATE"#,
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Purchase Order tidak ditemukan".to_string()))?;

    let status: String = po.get("status");
    if status == "RECEIVED" {
        return Err(AppError::BadRequest("PO ini sudah diterima sebelumnya".to_string()));
    }
    if status == "CANCELLED" {
        return Err(AppError::BadRequest("PO yang dibatalkan tidak bisa diterima".to_string()));
    }

    let po_number: String = po.get("poNumber");
    let supplier_id: i32 = po.get("supplierId");

    apply_receive_po_tx(&mut tx, id, &po_number, supplier_id, auth.id).await?;

    sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'UPDATE', 'PurchaseOrder', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(json!({ "poNumber": po_number, "status": "RECEIVED" }).to_string())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(json!({
        "id": id,
        "poNumber": po_number,
        "status": "RECEIVED",
        "message": "Barang PO diterima — stok dan HPP rata-rata otomatis diperbarui"
    })))
}

pub async fn cancel_purchase_order(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["stock.in_out", "product.crud"])?;

    let res = sqlx::query(
        r#"UPDATE purchase_orders SET status = 'CANCELLED' WHERE id = $1 AND status = 'ORDERED'"#,
    )
    .bind(id)
    .execute(&state.db)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::BadRequest(
            "PO tidak ditemukan atau sudah diterima/dibatalkan".to_string(),
        ));
    }

    Ok(Json(json!({ "message": "Purchase Order dibatalkan" })))
}
