use crate::{
    error::AppError,
    middleware::auth::AuthUser,
    state::SharedState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{PgPool, Row};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatRequest {
    pub message: String,
    #[serde(default)]
    pub history: Vec<ChatMessage>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CartSuggestionRequest {
    pub product_ids: Vec<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramTestRequest {
    pub bot_token: Option<String>,
    pub chat_id: Option<String>,
}

fn fmt_rp(val: f64) -> String {
    let neg = val < 0.0;
    let abs = val.abs().round() as i64;
    let s = abs.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    if neg {
        format!("-Rp {}", formatted)
    } else {
        format!("Rp {}", formatted)
    }
}

fn dec_f64(d: Decimal) -> f64 {
    d.to_string().parse::<f64>().unwrap_or(0.0)
}

pub async fn compute_anomalies(pool: &PgPool) -> Result<Vec<Value>, AppError> {
    let mut alerts: Vec<Value> = Vec::new();

    // 1. Negative cash shift variances in last 30 days
    let cash_rows = sqlx::query(
        r#"
        SELECT cs.id, cs.difference, cs."closedAt", u.name as cashier_name
        FROM cash_sessions cs
        LEFT JOIN users u ON u.id = cs."userId"
        WHERE cs.status = 'CLOSED'
          AND cs."closedAt" >= NOW() - INTERVAL '30 days'
          AND cs.difference IS NOT NULL
          AND cs.difference <= -10000
        ORDER BY cs."closedAt" DESC
        LIMIT 15
        "#,
    )
    .fetch_all(pool)
    .await?;

    for r in cash_rows {
        let diff = dec_f64(r.get::<Decimal, _>("difference"));
        let cashier = r
            .get::<Option<String>, _>("cashier_name")
            .unwrap_or_else(|| "Kasir".to_string());
        let sess_id: i32 = r.get("id");
        let closed_at: Option<chrono::NaiveDateTime> = r.get("closedAt");
        let severity = if diff <= -50000.0 { "HIGH" } else { "MEDIUM" };
        alerts.push(json!({
            "id": format!("cash-diff-{}", sess_id),
            "type": "CASH_VARIANCE",
            "severity": severity,
            "title": format!("Selisih Kas Minus di Sesi #{}", sess_id),
            "description": format!("Kasir {} mengalami selisih kas sebesar {} saat tutup shift.", cashier, fmt_rp(diff)),
            "cashier": cashier,
            "amount": diff,
            "detectedAt": closed_at,
        }));
    }

    // 2. Frequent VOID / REFUNDED transactions per cashier in last 14 days
    let void_rows = sqlx::query(
        r#"
        SELECT u.id as user_id, u.name as cashier_name,
               COUNT(s.id) as void_count,
               COALESCE(SUM(s."finalPrice"), 0) as void_total,
               MAX(s."updatedAt") as last_at
        FROM sales s
        JOIN users u ON u.id = s."userId"
        WHERE s.status IN ('VOIDED', 'REFUNDED')
          AND s."updatedAt" >= NOW() - INTERVAL '14 days'
        GROUP BY u.id, u.name
        HAVING COUNT(s.id) >= 2
        ORDER BY COUNT(s.id) DESC
        "#,
    )
    .fetch_all(pool)
    .await?;

    for r in void_rows {
        let count: i64 = r.get("void_count");
        let total = dec_f64(r.get::<Decimal, _>("void_total"));
        let cashier: String = r.get("cashier_name");
        let uid: i32 = r.get("user_id");
        let last_at: chrono::NaiveDateTime = r.get("last_at");
        let severity = if count >= 5 || total >= 250000.0 { "HIGH" } else { "MEDIUM" };
        alerts.push(json!({
            "id": format!("void-freq-{}", uid),
            "type": "HIGH_VOID_RATE",
            "severity": severity,
            "title": format!("Aktivitas Void/Refund Tinggi ({}x)", count),
            "description": format!("Kasir {} tercatat melakukan {} transaksi void/refund dalam 14 hari terakhir senilai {}.", cashier, count, fmt_rp(total)),
            "cashier": cashier,
            "amount": total,
            "detectedAt": last_at,
        }));
    }

    // 3. Unusually large order discounts (> 35% of subtotal) in last 14 days
    let disc_rows = sqlx::query(
        r#"
        SELECT s.id, s."receiptNumber", s."totalPrice", s."discountAmount", s.date, u.name as cashier_name
        FROM sales s
        LEFT JOIN users u ON u.id = s."userId"
        WHERE s.status = 'COMPLETED'
          AND s.date >= NOW() - INTERVAL '14 days'
          AND s."totalPrice" > 0
          AND s."discountAmount" >= (s."totalPrice" * 0.35)
          AND s."discountAmount" >= 20000
        ORDER BY s.date DESC
        LIMIT 10
        "#,
    )
    .fetch_all(pool)
    .await?;

    for r in disc_rows {
        let sale_id: i32 = r.get("id");
        let receipt: String = r.get("receiptNumber");
        let total = dec_f64(r.get::<Decimal, _>("totalPrice"));
        let disc = dec_f64(r.get::<Decimal, _>("discountAmount"));
        let pct = if total > 0.0 { (disc / total * 100.0).round() } else { 0.0 };
        let cashier = r
            .get::<Option<String>, _>("cashier_name")
            .unwrap_or_else(|| "Kasir".to_string());
        let dt: chrono::NaiveDateTime = r.get("date");
        alerts.push(json!({
            "id": format!("high-disc-{}", sale_id),
            "type": "EXCESSIVE_DISCOUNT",
            "severity": if pct >= 60.0 { "HIGH" } else { "LOW" },
            "title": format!("Diskon Besar {}% pada {}", pct, receipt),
            "description": format!("Kasir {} memproses potongan {} dari subtotal {} ({}%).", cashier, fmt_rp(disc), fmt_rp(total), pct),
            "cashier": cashier,
            "amount": disc,
            "detectedAt": dt,
        }));
    }

    Ok(alerts)
}

pub async fn get_anomalies(
    State(state): State<SharedState>,
    auth: AuthUser,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["report.view", "audit_log.full", "activity_log.view", "cash.reconcile"])?;

    let alerts = compute_anomalies(&state.db).await?;
    let high_count = alerts.iter().filter(|a| a["severity"] == "HIGH").count();

    Ok(Json(json!({
        "summary": {
            "total": alerts.len(),
            "high": high_count,
        },
        "anomalies": alerts,
    })))
}

/// Market Basket Analysis (Cross-Sell pairs), Slow-Moving Stock, & Smart Restock Velocity
pub async fn get_ai_insights(
    State(state): State<SharedState>,
    auth: AuthUser,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["report.view", "discount.manage", "product.view", "product.crud"])?;

    // 1. Market Basket Co-occurrence (last 90 days)
    let basket_rows = sqlx::query(
        r#"
        WITH recent_sales AS (
            SELECT id FROM sales WHERE status = 'COMPLETED' AND date >= NOW() - INTERVAL '90 days'
        ),
        prod_freq AS (
            SELECT sd."productId", COUNT(DISTINCT sd."saleId") as freq
            FROM sale_details sd
            JOIN recent_sales rs ON rs.id = sd."saleId"
            GROUP BY sd."productId"
        )
        SELECT a."productId" as prod_a_id, pa.name as prod_a_name, pa.price as prod_a_price,
               b."productId" as prod_b_id, pb.name as prod_b_name, pb.price as prod_b_price,
               COUNT(DISTINCT a."saleId") as co_count,
               pfa.freq as freq_a,
               pfb.freq as freq_b
        FROM sale_details a
        JOIN sale_details b ON a."saleId" = b."saleId" AND a."productId" < b."productId"
        JOIN recent_sales rs ON rs.id = a."saleId"
        JOIN products pa ON pa.id = a."productId" AND pa."isActive" = true
        JOIN products pb ON pb.id = b."productId" AND pb."isActive" = true
        JOIN prod_freq pfa ON pfa."productId" = a."productId"
        JOIN prod_freq pfb ON pfb."productId" = b."productId"
        GROUP BY a."productId", pa.name, pa.price, b."productId", pb.name, pb.price, pfa.freq, pfb.freq
        HAVING COUNT(DISTINCT a."saleId") >= 2
        ORDER BY co_count DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&state.db)
    .await?;

    let mut bundles = Vec::with_capacity(basket_rows.len());
    for r in basket_rows {
        let pa_price = dec_f64(r.get::<Decimal, _>("prod_a_price"));
        let pb_price = dec_f64(r.get::<Decimal, _>("prod_b_price"));
        let co_count: i64 = r.get("co_count");
        let freq_a: i64 = r.get("freq_a");
        let freq_b: i64 = r.get("freq_b");
        let min_freq = freq_a.min(freq_b).max(1) as f64;
        let confidence = ((co_count as f64 / min_freq) * 100.0).min(100.0).round();
        let combined = pa_price + pb_price;
        let suggested_bundle = ((combined * 0.92) / 500.0).round() * 500.0;

        bundles.push(json!({
            "productAId": r.get::<i32, _>("prod_a_id"),
            "productAName": r.get::<String, _>("prod_a_name"),
            "productAPrice": pa_price,
            "productBId": r.get::<i32, _>("prod_b_id"),
            "productBName": r.get::<String, _>("prod_b_name"),
            "productBPrice": pb_price,
            "coPurchaseCount": co_count,
            "confidencePercent": confidence,
            "normalCombinedPrice": combined,
            "suggestedBundlePrice": suggested_bundle,
            "suggestedSaving": (combined - suggested_bundle).max(0.0),
        }));
    }

    // 2. Slow-Moving Stock (active products with stock >= 3 and low sales in last 30 days)
    let slow_rows = sqlx::query(
        r#"
        SELECT p.id, p.name, p.sku, p.stock, p.price, COALESCE(p."costPrice", 0) as cost_price,
               c.name as category_name,
               COALESCE(sold.qty_30d, 0) as qty_30d
        FROM products p
        LEFT JOIN categories c ON c.id = p."categoryId"
        LEFT JOIN (
            SELECT sd."productId", SUM(sd.quantity) as qty_30d
            FROM sale_details sd
            JOIN sales s ON s.id = sd."saleId"
            WHERE s.status = 'COMPLETED' AND s.date >= NOW() - INTERVAL '30 days'
            GROUP BY sd."productId"
        ) sold ON sold."productId" = p.id
        WHERE p."isActive" = true AND p.stock >= 3 AND COALESCE(sold.qty_30d, 0) <= 3
        ORDER BY COALESCE(sold.qty_30d, 0) ASC, (p.stock * COALESCE(p."costPrice", p.price)) DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&state.db)
    .await?;

    let mut slow_moving = Vec::with_capacity(slow_rows.len());
    for r in slow_rows {
        let stock: i32 = r.get("stock");
        let price = dec_f64(r.get::<Decimal, _>("price"));
        let cost = dec_f64(r.get::<Decimal, _>("cost_price"));
        let qty_30d: i64 = r.get("qty_30d");
        let dead_val = stock as f64 * if cost > 0.0 { cost } else { price };
        slow_moving.push(json!({
            "productId": r.get::<i32, _>("id"),
            "name": r.get::<String, _>("name"),
            "sku": r.get::<Option<String>, _>("sku"),
            "category": r.get::<Option<String>, _>("category_name"),
            "stock": stock,
            "price": price,
            "sold30d": qty_30d,
            "tiedCapital": dead_val.round(),
            "suggestedDiscountPercent": if qty_30d == 0 { 15 } else { 10 },
        }));
    }

    // 3. Smart Restock Velocity (fast-moving products close to running out within 10 days)
    let restock_rows = sqlx::query(
        r#"
        SELECT p.id, p.name, p.stock, p."minStock", COALESCE(p."costPrice", 0) as cost_price,
               SUM(sd.quantity) as sold_30d
        FROM sale_details sd
        JOIN sales s ON s.id = sd."saleId"
        JOIN products p ON p.id = sd."productId"
        WHERE s.status = 'COMPLETED' AND s.date >= NOW() - INTERVAL '30 days' AND p."isActive" = true
        GROUP BY p.id, p.name, p.stock, p."minStock", p."costPrice"
        HAVING SUM(sd.quantity) >= 3
        ORDER BY (p.stock::float / NULLIF(SUM(sd.quantity)::float / 30.0, 0)) ASC
        LIMIT 10
        "#,
    )
    .fetch_all(&state.db)
    .await?;

    let mut restock = Vec::with_capacity(restock_rows.len());
    for r in restock_rows {
        let stock: i32 = r.get("stock");
        let sold_30d: i64 = r.get("sold_30d");
        let daily_rate = (sold_30d as f64) / 30.0;
        let days_left = if daily_rate > 0.0 {
            ((stock as f64) / daily_rate).floor() as i64
        } else {
            999
        };
        let suggested_order = ((daily_rate * 14.0).ceil() as i32 - stock).max(5);
        restock.push(json!({
            "productId": r.get::<i32, _>("id"),
            "name": r.get::<String, _>("name"),
            "stock": stock,
            "minStock": r.get::<i32, _>("minStock"),
            "sold30d": sold_30d,
            "dailyVelocity": (daily_rate * 10.0).round() / 10.0,
            "estimatedDaysLeft": days_left,
            "suggestedOrderQty": suggested_order,
            "estimatedCost": (suggested_order as f64 * dec_f64(r.get::<Decimal, _>("cost_price"))).round(),
        }));
    }

    Ok(Json(json!({
        "bundles": bundles,
        "slowMoving": slow_moving,
        "restockForecast": restock,
    })))
}

/// Real-time Kasir Cross-Sell Suggestions based on items currently in the cart
pub async fn get_cart_suggestions(
    State(state): State<SharedState>,
    _auth: AuthUser,
    Json(payload): Json<CartSuggestionRequest>,
) -> Result<Json<Value>, AppError> {
    if payload.product_ids.is_empty() {
        return Ok(Json(json!([])));
    }

    let rows = sqlx::query(
        r#"
        SELECT b."productId" as id, p.name, p.price, p.stock, p.image,
               COUNT(DISTINCT a."saleId") as co_count
        FROM sale_details a
        JOIN sale_details b ON a."saleId" = b."saleId" AND a."productId" != b."productId"
        JOIN sales s ON s.id = a."saleId" AND s.status = 'COMPLETED' AND s.date >= NOW() - INTERVAL '90 days'
        JOIN products p ON p.id = b."productId" AND p."isActive" = true AND p.stock > 0
        WHERE a."productId" = ANY($1)
          AND NOT (b."productId" = ANY($1))
        GROUP BY b."productId", p.name, p.price, p.stock, p.image
        ORDER BY co_count DESC
        LIMIT 3
        "#,
    )
    .bind(&payload.product_ids)
    .fetch_all(&state.db)
    .await?;

    let mut suggestions: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get::<i32, _>("id"),
                "name": r.get::<String, _>("name"),
                "price": r.get::<Decimal, _>("price"),
                "stock": r.get::<i32, _>("stock"),
                "image": r.get::<Option<String>, _>("image"),
                "reason": format!("Sering dibeli bareng ({}x)", r.get::<i64, _>("co_count")),
            })
        })
        .collect();

    // Fallback to top selling products not in cart if no co-occurrence found
    if suggestions.is_empty() {
        let fb_rows = sqlx::query(
            r#"
            SELECT p.id, p.name, p.price, p.stock, p.image, COALESCE(SUM(sd.quantity), 0) as sold
            FROM products p
            LEFT JOIN sale_details sd ON sd."productId" = p.id
            WHERE p."isActive" = true AND p.stock > 0 AND NOT (p.id = ANY($1))
            GROUP BY p.id
            ORDER BY sold DESC
            LIMIT 3
            "#,
        )
        .bind(&payload.product_ids)
        .fetch_all(&state.db)
        .await?;

        for r in fb_rows {
            suggestions.push(json!({
                "id": r.get::<i32, _>("id"),
                "name": r.get::<String, _>("name"),
                "price": r.get::<Decimal, _>("price"),
                "stock": r.get::<i32, _>("stock"),
                "image": r.get::<Option<String>, _>("image"),
                "reason": "Produk terlaris toko",
            }));
        }
    }

    Ok(Json(json!(suggestions)))
}

struct StoreSnapshot {
    store_name: String,
    today_rev: f64,
    today_tx: i64,
    week_rev: f64,
    prev_week_rev: f64,
    month_rev: f64,
    month_tx: i64,
    month_cogs: f64,
    month_opex: f64,
    top_products: Vec<(String, i64, f64)>,
    low_stock: Vec<(String, i32, i32)>,
    expiring_count: i64,
    expiring_items: Vec<(String, String, i32)>,
    kasbon_total: f64,
    kasbon_count: i64,
    peak_hour: Option<(i32, i64)>,
    slow_items: Vec<(String, i32, i64)>,
    anomalies_count: usize,
    anomaly_summary: Vec<String>,
}

async fn gather_store_snapshot(pool: &PgPool) -> Result<StoreSnapshot, AppError> {
    let store_name: String = sqlx::query_scalar(r#"SELECT "storeName" FROM store_settings WHERE id = 1"#)
        .fetch_optional(pool)
        .await?
        .unwrap_or_else(|| "TOKO AZNUN".to_string());

    let today_row = sqlx::query(
        r#"
        SELECT COALESCE(SUM("finalPrice"), 0) as rev, COUNT(id) as cnt
        FROM sales
        WHERE status = 'COMPLETED' AND date >= CURRENT_DATE
        "#,
    )
    .fetch_one(pool)
    .await?;

    let week_row = sqlx::query(
        r#"
        SELECT
            COALESCE(SUM(CASE WHEN date >= NOW() - INTERVAL '7 days' THEN "finalPrice" ELSE 0 END), 0) as cur_week,
            COALESCE(SUM(CASE WHEN date >= NOW() - INTERVAL '14 days' AND date < NOW() - INTERVAL '7 days' THEN "finalPrice" ELSE 0 END), 0) as prev_week
        FROM sales
        WHERE status = 'COMPLETED' AND date >= NOW() - INTERVAL '14 days'
        "#,
    )
    .fetch_one(pool)
    .await?;

    let month_row = sqlx::query(
        r#"
        SELECT COALESCE(SUM(s."finalPrice"), 0) as rev,
               COUNT(s.id) as cnt,
               COALESCE(SUM(COALESCE(c.cost, 0)), 0) as cogs
        FROM sales s
        LEFT JOIN (
            SELECT sd."saleId", SUM(COALESCE(p."costPrice", 0) * sd.quantity) as cost
            FROM sale_details sd JOIN products p ON p.id = sd."productId"
            GROUP BY sd."saleId"
        ) c ON c."saleId" = s.id
        WHERE s.status = 'COMPLETED' AND s.date >= NOW() - INTERVAL '30 days'
        "#,
    )
    .fetch_one(pool)
    .await?;

    let month_opex: Decimal = sqlx::query_scalar(
        r#"SELECT COALESCE(SUM(amount), 0) FROM expenses WHERE "expenseDate" >= CURRENT_DATE - INTERVAL '30 days'"#,
    )
    .fetch_one(pool)
    .await
    .unwrap_or(Decimal::ZERO);

    let top_rows = sqlx::query(
        r#"
        SELECT p.name, SUM(sd.quantity) as qty, COALESCE(SUM(sd.subtotal), 0) as rev
        FROM sale_details sd
        JOIN sales s ON s.id = sd."saleId"
        JOIN products p ON p.id = sd."productId"
        WHERE s.status = 'COMPLETED' AND s.date >= NOW() - INTERVAL '30 days'
        GROUP BY p.id, p.name
        ORDER BY qty DESC
        LIMIT 6
        "#,
    )
    .fetch_all(pool)
    .await?;

    let top_products = top_rows
        .into_iter()
        .map(|r| (r.get("name"), r.get("qty"), dec_f64(r.get("rev"))))
        .collect();

    let low_rows = sqlx::query(
        r#"
        SELECT name, stock, "minStock"
        FROM products
        WHERE "isActive" = true AND stock <= "minStock"
        ORDER BY stock ASC
        LIMIT 8
        "#,
    )
    .fetch_all(pool)
    .await?;

    let low_stock = low_rows
        .into_iter()
        .map(|r| (r.get("name"), r.get("stock"), r.get("minStock")))
        .collect();

    let exp_rows = sqlx::query(
        r#"
        SELECT p.name, b."expiryDate"::text as exp_date, b."remainingQuantity" as rem
        FROM product_batches b
        JOIN products p ON p.id = b."productId"
        WHERE b."remainingQuantity" > 0 AND b."expiryDate" <= (CURRENT_DATE + INTERVAL '30 days')::date
        ORDER BY b."expiryDate" ASC
        LIMIT 8
        "#,
    )
    .fetch_all(pool)
    .await?;

    let expiring_count = exp_rows.len() as i64;
    let expiring_items = exp_rows
        .into_iter()
        .map(|r| (r.get("name"), r.get("exp_date"), r.get("rem")))
        .collect();

    let kasbon_row = sqlx::query(
        r#"SELECT COALESCE(SUM("remainingAmount"), 0) as total, COUNT(id) as cnt FROM customer_debts WHERE status != 'PAID'"#,
    )
    .fetch_one(pool)
    .await?;

    let peak_row = sqlx::query(
        r#"
        SELECT EXTRACT(HOUR FROM date)::int as hr, COUNT(id) as cnt
        FROM sales
        WHERE status = 'COMPLETED' AND date >= NOW() - INTERVAL '30 days'
        GROUP BY hr
        ORDER BY cnt DESC
        LIMIT 1
        "#,
    )
    .fetch_optional(pool)
    .await?;

    let slow_rows = sqlx::query(
        r#"
        SELECT p.name, p.stock, COALESCE(SUM(sd.quantity), 0) as sold
        FROM products p
        LEFT JOIN sale_details sd ON sd."productId" = p.id
        LEFT JOIN sales s ON s.id = sd."saleId" AND s.status = 'COMPLETED' AND s.date >= NOW() - INTERVAL '30 days'
        WHERE p."isActive" = true AND p.stock >= 5
        GROUP BY p.id, p.name, p.stock
        ORDER BY sold ASC, p.stock DESC
        LIMIT 5
        "#,
    )
    .fetch_all(pool)
    .await?;

    let slow_items = slow_rows
        .into_iter()
        .map(|r| (r.get("name"), r.get("stock"), r.get("sold")))
        .collect();

    let anomalies = compute_anomalies(pool).await.unwrap_or_default();
    let anomaly_summary = anomalies
        .iter()
        .take(5)
        .map(|a| format!("[{}] {}: {}", a["severity"].as_str().unwrap_or(""), a["title"].as_str().unwrap_or(""), a["description"].as_str().unwrap_or("")))
        .collect();

    Ok(StoreSnapshot {
        store_name,
        today_rev: dec_f64(today_row.get("rev")),
        today_tx: today_row.get("cnt"),
        week_rev: dec_f64(week_row.get("cur_week")),
        prev_week_rev: dec_f64(week_row.get("prev_week")),
        month_rev: dec_f64(month_row.get("rev")),
        month_tx: month_row.get("cnt"),
        month_cogs: dec_f64(month_row.get("cogs")),
        month_opex: dec_f64(month_opex),
        top_products,
        low_stock,
        expiring_count,
        expiring_items,
        kasbon_total: dec_f64(kasbon_row.get("total")),
        kasbon_count: kasbon_row.get("cnt"),
        peak_hour: peak_row.map(|r| (r.get("hr"), r.get("cnt"))),
        slow_items,
        anomalies_count: anomalies.len(),
        anomaly_summary,
    })
}

fn build_context_text(snap: &StoreSnapshot) -> String {
    let gross_profit = snap.month_rev - snap.month_cogs;
    let net_profit = gross_profit - snap.month_opex;
    let week_delta = if snap.prev_week_rev > 0.0 {
        ((snap.week_rev - snap.prev_week_rev) / snap.prev_week_rev * 100.0).round()
    } else {
        0.0
    };

    let top_txt = snap
        .top_products
        .iter()
        .enumerate()
        .map(|(i, (n, q, r))| format!("{}. {} ({} pcs, {})", i + 1, n, q, fmt_rp(*r)))
        .collect::<Vec<_>>()
        .join("\n");

    let low_txt = if snap.low_stock.is_empty() {
        "Tidak ada stok rendah.".to_string()
    } else {
        snap.low_stock
            .iter()
            .map(|(n, s, m)| format!("- {} (sisa {}, min {})", n, s, m))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let exp_txt = if snap.expiring_items.is_empty() {
        "Tidak ada batch mendekati kadaluarsa dalam 30 hari.".to_string()
    } else {
        snap.expiring_items
            .iter()
            .map(|(n, d, q)| format!("- {} (exp {}, sisa {} pcs)", n, d, q))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let slow_txt = snap
        .slow_items
        .iter()
        .map(|(n, s, q)| format!("- {} (stok {}, terjual 30h: {} pcs)", n, s, q))
        .collect::<Vec<_>>()
        .join("\n");

    let anom_txt = if snap.anomaly_summary.is_empty() {
        "Tidak ada anomali kasir terdeteksi.".to_string()
    } else {
        snap.anomaly_summary.join("\n")
    };

    let peak_txt = match snap.peak_hour {
        Some((hr, cnt)) => format!("{:02}:00 - {:02}:59 ({} transaksi dalam 30 hari)", hr, hr, cnt),
        None => "Belum cukup data".to_string(),
    };

    format!(
        "DATA REAL-TIME TOKO {} (Per {}):\n\
        - Hari ini: Omzet {} ({} transaksi)\n\
        - 7 hari terakhir: {} vs minggu sebelumnya {} (perubahan {}%)\n\
        - 30 hari terakhir: Omzet {} ({} transaksi) | HPP {} | Laba Kotor {} | Pengeluaran OpEx {} | Laba Bersih (Net Profit) {}\n\
        - Piutang Kasbon Aktif: {} ({} catatan belum lunas)\n\
        - Jam Paling Ramai: {}\n\n\
        PRODUK TERLARIS (30 Hari):\n{}\n\n\
        STOK RENDAH / HABIS:\n{}\n\n\
        BATCH MENDEKATI KEDALUWARSA (<= 30 Hari):\n{}\n\n\
        PRODUK SLOW-MOVING:\n{}\n\n\
        ANOMALI KASIR:\n{}",
        snap.store_name,
        chrono::Local::now().format("%d/%m/%Y %H:%M WIB"),
        fmt_rp(snap.today_rev),
        snap.today_tx,
        fmt_rp(snap.week_rev),
        fmt_rp(snap.prev_week_rev),
        week_delta,
        fmt_rp(snap.month_rev),
        snap.month_tx,
        fmt_rp(snap.month_cogs),
        fmt_rp(gross_profit),
        fmt_rp(snap.month_opex),
        fmt_rp(net_profit),
        fmt_rp(snap.kasbon_total),
        snap.kasbon_count,
        peak_txt,
        top_txt,
        low_txt,
        exp_txt,
        slow_txt,
        anom_txt
    )
}

fn build_local_smart_reply(question: &str, snap: &StoreSnapshot) -> String {
    let q = question.to_lowercase();
    let gross_profit = snap.month_rev - snap.month_cogs;
    let net_profit = gross_profit - snap.month_opex;
    let net_margin = if snap.month_rev > 0.0 {
        (net_profit / snap.month_rev * 1000.0).round() / 10.0
    } else {
        0.0
    };

    if q.contains("profit") || q.contains("laba") || q.contains("untung") || q.contains("rugi") || q.contains("opex") || q.contains("pengeluaran") {
        return format!(
            "**Ringkasan Laba Rugi 30 Hari Terakhir ({})**\n\n\
            - **Omzet Penjualan:** {} ({} transaksi)\n\
            - **Total HPP (Modal):** {}\n\
            - **Laba Kotor:** {}\n\
            - **Pengeluaran Operasional (OpEx):** {}\n\
            - **Laba Bersih (Net Profit):** **{}** (margin **{}%**)\n\n\
            *Tips:* Catat biaya listrik, gaji, dan plastik di menu **Pengeluaran & Laba Rugi** agar perhitungan margin bersih makin akurat.",
            snap.store_name,
            fmt_rp(snap.month_rev),
            snap.month_tx,
            fmt_rp(snap.month_cogs),
            fmt_rp(gross_profit),
            fmt_rp(snap.month_opex),
            fmt_rp(net_profit),
            net_margin
        );
    }

    if q.contains("laris") || q.contains("top") || q.contains("favorit") || q.contains("paling laku") {
        let lines = snap
            .top_products
            .iter()
            .enumerate()
            .map(|(i, (n, qty, rev))| format!("{}. **{}** — {} pcs ({})", i + 1, n, qty, fmt_rp(*rev)))
            .collect::<Vec<_>>()
            .join("\n");
        return format!(
            "**Produk Terlaris 30 Hari Terakhir:**\n{}\n\n\
            Pastikan stok produk di atas selalu aman minimal untuk kebutuhan 7–14 hari ke depan.",
            if lines.is_empty() { "Belum ada data penjualan.".to_string() } else { lines }
        );
    }

    if q.contains("stok") || q.contains("habis") || q.contains("kulak") || q.contains("restock") || q.contains("order") {
        let lines = snap
            .low_stock
            .iter()
            .map(|(n, s, m)| format!("- **{}**: sisa **{}** (batas min: {})", n, s, m))
            .collect::<Vec<_>>()
            .join("\n");
        return format!(
            "**Status Stok Kritis ({} produk):**\n{}\n\n\
            Kamu bisa langsung buat Purchase Order (PO) ke supplier di menu **Supplier & PO** agar stok dan HPP rata-rata otomatis ter-update.",
            snap.low_stock.len(),
            if lines.is_empty() { "Semua stok masih aman di atas batas minimum." .to_string() } else { lines }
        );
    }

    if q.contains("exp") || q.contains("kadaluarsa") || q.contains("kedaluwarsa") || q.contains("basi") {
        let lines = snap
            .expiring_items
            .iter()
            .map(|(n, d, q)| format!("- **{}**: Exp **{}** (sisa {} pcs)", n, d, q))
            .collect::<Vec<_>>()
            .join("\n");
        return format!(
            "**Pemantauan Kedaluwarsa (≤ 30 Hari): {} batch**\n{}\n\n\
            Buka menu **Stok → Tab Kedaluwarsa (FEFO)** untuk langsung membuat promo cuci gudang pada produk mendekati expired.",
            snap.expiring_count,
            if lines.is_empty() { "Belum ada batch yang mendekati tanggal kedaluwarsa.".to_string() } else { lines }
        );
    }

    if q.contains("kasbon") || q.contains("piutang") || q.contains("hutang") || q.contains("utang") {
        return format!(
            "**Ringkasan Kasbon / Piutang Pelanggan:**\n\
            - Total piutang aktif belum lunas: **{}**\n\
            - Jumlah catatan kasbon aktif: **{} transaksi**\n\n\
            Cek rincian cicilan & kirim pengingat WhatsApp langsung di menu **Kasbon & Piutang**.",
            fmt_rp(snap.kasbon_total),
            snap.kasbon_count
        );
    }

    if q.contains("slow") || q.contains("sepi") || q.contains("menumpuk") || q.contains("promo") || q.contains("bundle") {
        let lines = snap
            .slow_items
            .iter()
            .map(|(n, s, sold)| format!("- **{}**: stok **{} pcs**, terjual 30 hari terakhir hanya **{} pcs**", n, s, sold))
            .collect::<Vec<_>>()
            .join("\n");
        return format!(
            "**Produk Slow-Moving (Perlu Promo / Bundling):**\n{}\n\n\
            Saran: Gunakan menu **AI Insights** untuk melihat pasangan bundling *Market Basket Analysis* dan buat diskon 10–15% untuk mencairkan modal yang mengendap.",
            if lines.is_empty() { "Tidak ada stok slow-moving yang signifikan.".to_string() } else { lines }
        );
    }

    if q.contains("jam") || q.contains("ramai") || q.contains("peak") {
        let peak_txt = match snap.peak_hour {
            Some((hr, cnt)) => format!("**{:02}:00 – {:02}:59 WIB** ({} transaksi dalam 30 hari terakhir)", hr, hr, cnt),
            None => "Belum cukup data transaksi".to_string(),
        };
        return format!(
            "**Analisis Jam Ramai Toko:**\n\
            Jam paling sibuk di {} adalah {}.\n\n\
            *Saran operasional:* Pastikan kasir utama standby & stok produk terlaris sudah di-restock sebelum jam tersebut.",
            snap.store_name, peak_txt
        );
    }

    if q.contains("anomali") || q.contains("curang") || q.contains("fraud") || q.contains("selisih") || q.contains("void") {
        let lines = snap.anomaly_summary.join("\n");
        return format!(
            "**Deteksi Anomali Kasir ({} temuan):**\n{}\n\n\
            Aktifkan notifikasi **Telegram Bot** di menu Pengaturan agar setiap tutup shift & anomali langsung terkirim ke HP Owner.",
            snap.anomalies_count,
            if lines.is_empty() { "Aman! Tidak ditemukan anomali selisih kas atau void berlebihan." .to_string() } else { lines }
        );
    }

    // Default comprehensive executive summary
    let week_change = if snap.prev_week_rev > 0.0 {
        let pct = ((snap.week_rev - snap.prev_week_rev) / snap.prev_week_rev * 100.0).round();
        if pct >= 0.0 { format!("naik +{}%", pct) } else { format!("turun {}%", pct) }
    } else {
        "stabil".to_string()
    };

    format!(
        "**Ringkasan Eksekutif {}**\n\n\
        - **Omzet Hari Ini:** {} ({} transaksi)\n\
        - **Tren 7 Hari:** {} ({} dibanding minggu lalu {})\n\
        - **Laba Bersih 30 Hari:** **{}** (Omzet {} − HPP {} − OpEx {})\n\
        - **Perhatian Cepat:** {} produk stok rendah · {} batch dekat expired · Piutang kasbon {} · {} temuan anomali kasir\n\n\
        Kamu bisa tanya lebih spesifik, misalnya: *\"produk terlaris\"*, *\"laba rugi\"*, *\"stok menipis\"*, *\"barang slow moving\"*, *\"kasbon aktif\"*, *\"jam paling ramai\"*, atau *\"anomali kasir\"*.",
        snap.store_name,
        fmt_rp(snap.today_rev),
        snap.today_tx,
        fmt_rp(snap.week_rev),
        week_change,
        fmt_rp(snap.prev_week_rev),
        fmt_rp(net_profit),
        fmt_rp(snap.month_rev),
        fmt_rp(snap.month_cogs),
        fmt_rp(snap.month_opex),
        snap.low_stock.len(),
        snap.expiring_count,
        fmt_rp(snap.kasbon_total),
        snap.anomalies_count
    )
}

pub async fn ai_chat(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<AiChatRequest>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["report.view", "transaction.create"])?;

    let msg = payload.message.trim();
    if msg.is_empty() {
        return Err(AppError::BadRequest("Pertanyaan tidak boleh kosong".to_string()));
    }

    let snap = gather_store_snapshot(&state.db).await?;
    let context = build_context_text(&snap);

    let cfg_row = sqlx::query(
        r#"SELECT "aiProvider", "aiApiKey", "aiModel", "aiBaseUrl" FROM store_settings WHERE id = 1"#,
    )
    .fetch_optional(&state.db)
    .await?;

    let (provider, api_key, model, base_url) = match cfg_row {
        Some(r) => (
            r.get::<String, _>("aiProvider"),
            r.get::<Option<String>, _>("aiApiKey"),
            r.get::<String, _>("aiModel"),
            r.get::<Option<String>, _>("aiBaseUrl"),
        ),
        None => ("local".to_string(), None, "gemini-2.5-flash".to_string(), None),
    };

    let system_prompt = format!(
        "Kamu adalah Asisten Bisnis AI profesional untuk sistem kasir ritel {}. \
        Jawab selalu dalam Bahasa Indonesia yang ringkas, jelas, berbasis angka nyata di bawah ini, dan berikan 1-2 saran aksi praktis. \
        Jangan mengarang angka yang tidak ada di data.\n\n{}",
        snap.store_name, context
    );

    let client = &state.http_client;
    let validated_base_url = crate::handlers::settings::validate_ai_base_url(&provider, &base_url)
        .ok()
        .flatten();

    let mut used_provider = "local".to_string();
    let mut external_reply: Option<String> = None;
    let mut warning: Option<String> = None;

    if provider == "gemini" {
        if let Some(key) = api_key.as_deref().filter(|k| !k.trim().is_empty()) {
            let mdl = if model.trim().is_empty() { "gemini-2.5-flash" } else { model.trim() };
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
                mdl, key.trim()
            );
            let mut contents = Vec::new();
            for h in payload.history.iter().rev().take(6).rev() {
                let role = if h.role == "assistant" { "model" } else { "user" };
                contents.push(json!({ "role": role, "parts": [{ "text": h.content }] }));
            }
            contents.push(json!({ "role": "user", "parts": [{ "text": msg }] }));

            let body = json!({
                "systemInstruction": { "parts": [{ "text": system_prompt }] },
                "contents": contents,
                "generationConfig": { "temperature": 0.35, "maxOutputTokens": 900 }
            });

            match client.post(&url).json(&body).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(v) = resp.json::<Value>().await {
                        if let Some(text) = v["candidates"][0]["content"]["parts"][0]["text"].as_str() {
                            external_reply = Some(text.to_string());
                            used_provider = format!("gemini ({})", mdl);
                        }
                    }
                }
                Ok(resp) => {
                    warning = Some(format!("Gemini HTTP {}, memakai analisis lokal otomatis", resp.status()));
                }
                Err(e) => {
                    warning = Some(format!("Gagal menghubungi Gemini ({}), memakai analisis lokal otomatis", e));
                }
            }
        } else {
            warning = Some("API Key Gemini belum diisi di Pengaturan — memakai analisis lokal".to_string());
        }
    } else if provider == "openai" {
        if let Some(key) = api_key.as_deref().filter(|k| !k.trim().is_empty()) {
            let base = validated_base_url
                .as_deref()
                .unwrap_or("https://api.openai.com/v1");
            let mdl = if model.trim().is_empty() { "gpt-4o-mini" } else { model.trim() };
            let url = format!("{}/chat/completions", base);

            let mut messages = vec![json!({ "role": "system", "content": system_prompt })];
            for h in payload.history.iter().rev().take(6).rev() {
                messages.push(json!({ "role": h.role, "content": h.content }));
            }
            messages.push(json!({ "role": "user", "content": msg }));

            let body = json!({
                "model": mdl,
                "messages": messages,
                "temperature": 0.35
            });

            match client.post(&url).bearer_auth(key.trim()).json(&body).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(v) = resp.json::<Value>().await {
                        if let Some(text) = v["choices"][0]["message"]["content"].as_str() {
                            external_reply = Some(text.to_string());
                            used_provider = format!("openai ({})", mdl);
                        }
                    }
                }
                Ok(resp) => {
                    warning = Some(format!("OpenAI API HTTP {}, memakai analisis lokal otomatis", resp.status()));
                }
                Err(e) => {
                    warning = Some(format!("Gagal menghubungi OpenAI API ({}), memakai analisis lokal otomatis", e));
                }
            }
        } else {
            warning = Some("API Key OpenAI belum diisi di Pengaturan — memakai analisis lokal".to_string());
        }
    } else if provider == "ollama" {
        let base = validated_base_url
            .as_deref()
            .unwrap_or("http://localhost:11434");
        let mdl = if model.trim().is_empty() { "llama3.2" } else { model.trim() };
        let url = format!("{}/api/chat", base);

        let mut messages = vec![json!({ "role": "system", "content": system_prompt })];
        for h in payload.history.iter().rev().take(6).rev() {
            messages.push(json!({ "role": h.role, "content": h.content }));
        }
        messages.push(json!({ "role": "user", "content": msg }));

        let body = json!({
            "model": mdl,
            "messages": messages,
            "stream": false
        });

        match client.post(&url).json(&body).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(v) = resp.json::<Value>().await {
                    if let Some(text) = v["message"]["content"].as_str() {
                        external_reply = Some(text.to_string());
                        used_provider = format!("ollama ({})", mdl);
                    }
                }
            }
            Ok(resp) => {
                warning = Some(format!("Ollama HTTP {}, memakai analisis lokal otomatis", resp.status()));
            }
            Err(e) => {
                warning = Some(format!("Ollama tidak aktif ({}), memakai analisis lokal otomatis", e));
            }
        }
    }

    let reply = external_reply.unwrap_or_else(|| build_local_smart_reply(msg, &snap));

    Ok(Json(json!({
        "reply": reply,
        "provider": used_provider,
        "warning": warning,
        "generatedAt": chrono::Local::now().to_rfc3339(),
    })))
}

async fn send_telegram_message(
    client: &reqwest::Client,
    bot_token: &str,
    chat_id: &str,
    text: &str,
) -> Result<(), String> {
    let url = format!("https://api.telegram.org/bot{}/sendMessage", bot_token.trim());
    let resp = client
        .post(&url)
        .timeout(std::time::Duration::from_secs(12))
        .json(&json!({
            "chat_id": chat_id.trim(),
            "text": text,
            "parse_mode": "HTML",
            "disable_web_page_preview": true
        }))
        .send()
        .await
        .map_err(|e| format!("Gagal konek ke Telegram: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Telegram API error ({}): {}", status, body));
    }
    Ok(())
}

pub async fn build_shift_report_text(pool: &PgPool, session_id: i32) -> Result<(String, String), AppError> {
    let store_name: String = sqlx::query_scalar(r#"SELECT "storeName" FROM store_settings WHERE id = 1"#)
        .fetch_optional(pool)
        .await?
        .unwrap_or_else(|| "TOKO AZNUN".to_string());

    let s = sqlx::query(
        r#"
        SELECT cs.id, cs."openingBalance", cs."closingBalance", cs."expectedBalance", cs.difference,
               cs.status, cs.notes, cs."openedAt", cs."closedAt",
               u.name as cashier_name
        FROM cash_sessions cs
        LEFT JOIN users u ON u.id = cs."userId"
        WHERE cs.id = $1
        "#,
    )
    .bind(session_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Sesi kas tidak ditemukan".to_string()))?;

    let cashier = s
        .get::<Option<String>, _>("cashier_name")
        .unwrap_or_else(|| "Kasir".to_string());
    let opening = dec_f64(s.get::<Decimal, _>("openingBalance"));
    let closing = s.get::<Option<Decimal>, _>("closingBalance").map(dec_f64).unwrap_or(0.0);
    let expected = s.get::<Option<Decimal>, _>("expectedBalance").map(dec_f64).unwrap_or(0.0);
    let diff = s.get::<Option<Decimal>, _>("difference").map(dec_f64).unwrap_or(0.0);
    let notes = s.get::<Option<String>, _>("notes").unwrap_or_default();

    let sales_stats = sqlx::query(
        r#"
        SELECT COUNT(id) as tx_count,
               COALESCE(SUM("finalPrice"), 0) as total_rev,
               COUNT(CASE WHEN status IN ('VOIDED','REFUNDED') THEN 1 END) as void_count
        FROM sales
        WHERE "cashSessionId" = $1 AND status = 'COMPLETED'
        "#,
    )
    .bind(session_id)
    .fetch_one(pool)
    .await?;

    let tx_count: i64 = sales_stats.get("tx_count");
    let total_rev = dec_f64(sales_stats.get("total_rev"));

    let void_cnt: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(id) FROM sales WHERE "cashSessionId" = $1 AND status IN ('VOIDED','REFUNDED')"#,
    )
    .bind(session_id)
    .fetch_one(pool)
    .await
    .unwrap_or(0);

    let low_stock_cnt: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM products WHERE "isActive" = true AND stock <= "minStock""#,
    )
    .fetch_one(pool)
    .await
    .unwrap_or(0);

    let anomaly_line = if diff <= -10000.0 || void_cnt >= 2 {
        format!(
            "\n⚠️ PERINGATAN ANOMALI: Selisih kas {} | Void/Refund shift ini: {}x",
            fmt_rp(diff),
            void_cnt
        )
    } else {
        "\n✅ Status Shift: Normal (tidak ada anomali)".to_string()
    };

    let now_str = chrono::Local::now().format("%d/%m/%Y %H:%M WIB").to_string();

    let html_msg = format!(
        "<b>📊 LAPORAN TUTUP SHIFT — {}</b>\n\
        Sesi: <b>#{}</b> | Kasir: <b>{}</b>\n\
        Waktu: {}\n\
        ────────────────────\n\
        🛒 Transaksi: <b>{}</b> | Omzet: <b>{}</b>\n\
        💵 Saldo Awal: {}\n\
        🧮 Ekspektasi Laci: {}\n\
        💰 Saldo Aktual: <b>{}</b>\n\
        ⚖️ Selisih Kas: <b>{}</b>\n\
        📦 Stok Kritis: {} produk{}\n{}",
        store_name,
        session_id,
        cashier,
        now_str,
        tx_count,
        fmt_rp(total_rev),
        fmt_rp(opening),
        fmt_rp(expected),
        fmt_rp(closing),
        fmt_rp(diff),
        low_stock_cnt,
        anomaly_line,
        if notes.trim().is_empty() { String::new() } else { format!("📝 Catatan: {}", notes.trim()) }
    );

    let wa_plain = format!(
        "*LAPORAN TUTUP SHIFT — {}*\n\
        Sesi: #{} | Kasir: {}\n\
        Waktu: {}\n\
        --------------------\n\
        Transaksi: {} | Omzet: {}\n\
        Saldo Awal: {}\n\
        Ekspektasi Laci: {}\n\
        Saldo Aktual: {}\n\
        Selisih Kas: {}\n\
        Stok Kritis: {} produk{}{}",
        store_name,
        session_id,
        cashier,
        now_str,
        tx_count,
        fmt_rp(total_rev),
        fmt_rp(opening),
        fmt_rp(expected),
        fmt_rp(closing),
        fmt_rp(diff),
        low_stock_cnt,
        anomaly_line,
        if notes.trim().is_empty() { String::new() } else { format!("\nCatatan: {}", notes.trim()) }
    );

    Ok((html_msg, wa_plain))
}

/// Non-blocking background notification triggered automatically when a cash shift is closed
pub fn spawn_shift_close_telegram_alert(pool: PgPool, http_client: reqwest::Client, session_id: i32) {
    tokio::spawn(async move {
        let cfg = sqlx::query(
            r#"
            SELECT "telegramBotToken", "telegramChatId", "telegramNotifyShiftClose", "telegramNotifyAnomaly"
            FROM store_settings
            WHERE id = 1
            "#,
        )
        .fetch_optional(&pool)
        .await;

        let Ok(Some(row)) = cfg else { return; };
        let notify_shift: bool = row.get("telegramNotifyShiftClose");
        let notify_anom: bool = row.get("telegramNotifyAnomaly");
        let token: Option<String> = row.get("telegramBotToken");
        let chat_id: Option<String> = row.get("telegramChatId");

        let (Some(tok), Some(cid)) = (
            token.filter(|s| !s.trim().is_empty()),
            chat_id.filter(|s| !s.trim().is_empty()),
        ) else {
            return;
        };

        if !notify_shift && !notify_anom {
            return;
        }

        if let Ok((html_msg, _)) = build_shift_report_text(&pool, session_id).await {
            let has_anomaly = html_msg.contains("PERINGATAN ANOMALI");
            if notify_shift || (notify_anom && has_anomaly) {
                if let Err(e) = send_telegram_message(&http_client, &tok, &cid, &html_msg).await {
                    tracing::warn!("Telegram shift notification failed: {}", e);
                } else {
                    tracing::info!("Telegram shift report #{} sent successfully.", session_id);
                }
            }
        }
    });
}

pub async fn get_shift_summary_report(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(session_id): Path<i32>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["cash.open_shift", "cash.reconcile", "report.view"])?;

    let (telegram_html, whatsapp_text) = build_shift_report_text(&state.db, session_id).await?;
    let owner_wa: Option<String> = sqlx::query_scalar(r#"SELECT "ownerWhatsapp" FROM store_settings WHERE id = 1"#)
        .fetch_optional(&state.db)
        .await?
        .flatten();

    Ok(Json(json!({
        "sessionId": session_id,
        "whatsappText": whatsapp_text,
        "telegramHtml": telegram_html,
        "ownerWhatsapp": owner_wa,
    })))
}

pub async fn test_telegram_notification(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<TelegramTestRequest>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["role.manage", "product.crud", "report.view"])?;

    let cfg = sqlx::query(r#"SELECT "storeName", "telegramBotToken", "telegramChatId" FROM store_settings WHERE id = 1"#)
        .fetch_optional(&state.db)
        .await?;

    let (store_name, saved_tok, saved_cid) = match cfg {
        Some(r) => (
            r.get::<String, _>("storeName"),
            r.get::<Option<String>, _>("telegramBotToken"),
            r.get::<Option<String>, _>("telegramChatId"),
        ),
        None => ("TOKO AZNUN".to_string(), None, None),
    };

    let token = payload
        .bot_token
        .filter(|s| !s.trim().is_empty())
        .or(saved_tok)
        .ok_or_else(|| AppError::BadRequest("Telegram Bot Token belum diisi".to_string()))?;

    let chat_id = payload
        .chat_id
        .filter(|s| !s.trim().is_empty())
        .or(saved_cid)
        .ok_or_else(|| AppError::BadRequest("Telegram Chat ID belum diisi".to_string()))?;

    let msg = format!(
        "<b>✅ Tes Koneksi Bot Berhasil — {}</b>\n\
        Notifikasi otomatis Tutup Shift & Deteksi Anomali Kasir aktif.\n\
        Waktu: {}",
        store_name,
        chrono::Local::now().format("%d/%m/%Y %H:%M WIB")
    );

    send_telegram_message(&state.http_client, &token, &chat_id, &msg)
        .await
        .map_err(AppError::BadRequest)?;

    Ok(Json(json!({
        "success": true,
        "message": "Pesan tes berhasil dikirim ke Telegram Owner!"
    })))
}
