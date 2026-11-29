use crate::{
    error::AppError,
    handlers::discount::{calculate_order_promo_amount, select_best_wholesale_discount, tier_rank, WholesaleRule},
    middleware::auth::AuthUser,
    models::{Discount, DiscountType},
    state::SharedState,
};
use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    Json,
};
use rand::Rng;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

#[derive(Debug, Deserialize)]
pub struct SalesFilter {
    pub status: Option<String>,
    #[serde(rename = "startDate")]
    pub start_date: Option<String>,
    #[serde(rename = "endDate")]
    pub end_date: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ReasonPayload {
    pub reason: String,
}

fn generate_receipt_number() -> String {
    let now = chrono::Local::now();
    let date_str = now.format("%Y%m%d").to_string();
    let mut rng = rand::thread_rng();
    let rand_num: u32 = rng.gen_range(100000..999999);
    format!("RCP-{}-{:X}", date_str, rand_num)
}

fn parse_decimal(v: &Value) -> Option<Decimal> {
    match v {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(Decimal::from(i))
            } else if let Some(f) = n.as_f64() {
                let s = format!("{}", f);
                s.parse::<Decimal>().ok()
            } else {
                None
            }
        }
        Value::String(s) => s.parse::<Decimal>().ok(),
        _ => None,
    }
}

pub async fn create_sale(
    State(state): State<SharedState>,
    auth: AuthUser,
    headers: HeaderMap,
    Json(raw_val): Json<Value>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["transaction.create"])?;

    // Optional Idempotency-Key (header or JSON field) prevents duplicate charges on flaky mobile/ngrok retries
    let idempotency_key: Option<String> = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .map(String::from)
        .or_else(|| {
            raw_val
                .get("idempotencyKey")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 128)
                .map(String::from)
        });

    if let Some(ref idem_key) = idempotency_key {
        if let Some(existing) = sqlx::query(
            r#"
            SELECT id, "receiptNumber", date, "totalPrice", "discountAmount", "finalPrice", status::text
            FROM sales
            WHERE "idempotencyKey" = $1
            "#,
        )
        .bind(idem_key)
        .fetch_optional(&state.db)
        .await?
        {
            return Ok(Json(json!({
                "id": existing.get::<i32, _>("id"),
                "receiptNumber": existing.get::<String, _>("receiptNumber"),
                "date": existing.get::<chrono::NaiveDateTime, _>("date"),
                "totalPrice": existing.get::<Decimal, _>("totalPrice"),
                "discountAmount": existing.get::<Decimal, _>("discountAmount"),
                "finalPrice": existing.get::<Decimal, _>("finalPrice"),
                "status": existing.get::<String, _>("status"),
                "idempotentReplay": true,
                "message": "Sale already processed (idempotent replay)"
            })));
        }
    }

    let raw_items = raw_val
        .get("details")
        .or_else(|| raw_val.get("items"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| AppError::BadRequest("Item transaksi tidak ditemukan".to_string()))?;

    if raw_items.is_empty() {
        return Err(AppError::BadRequest("Keranjang belanja tidak boleh kosong".to_string()));
    }

    struct RawItemInput {
        product_id: i32,
        variant_id: Option<i32>,
        quantity: i32,
        discount_amount: Decimal,
    }

    let mut raw_parsed_items = Vec::with_capacity(raw_items.len());
    for it in raw_items {
        let product_id = it
            .get("productId")
            .or_else(|| it.get("id"))
            .and_then(|v| v.as_i64())
            .ok_or_else(|| AppError::BadRequest("ID produk tidak valid".to_string()))? as i32;

        let variant_id = it.get("variantId").and_then(|v| v.as_i64()).map(|x| x as i32);
        let quantity = it
            .get("quantity")
            .and_then(|v| v.as_i64())
            .ok_or_else(|| AppError::BadRequest("Jumlah item tidak valid".to_string()))? as i32;

        if quantity <= 0 || quantity > 10_000 {
            return Err(AppError::BadRequest(
                "Jumlah pembelian setiap produk harus lebih dari 0".to_string(),
            ));
        }

        let discount_amount = it
            .get("discountAmount")
            .or_else(|| it.get("discount"))
            .and_then(parse_decimal)
            .unwrap_or(Decimal::ZERO);

        if discount_amount < Decimal::ZERO {
            return Err(AppError::BadRequest(
                "Diskon item tidak boleh bernilai negatif".to_string(),
            ));
        }

        raw_parsed_items.push(RawItemInput {
            product_id,
            variant_id,
            quantity,
            discount_amount,
        });
    }

    let customer_id = raw_val.get("customerId").and_then(|v| v.as_i64()).map(|x| x as i32);
    let notes = raw_val
        .get("notes")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(ref n) = notes {
        if n.len() > 500 {
            return Err(AppError::BadRequest(
                "Catatan transaksi maksimal 500 karakter".to_string(),
            ));
        }
    }

    let receipt_number = generate_receipt_number();

    // Fetch POS operational rules (requireOpenShift, taxRate, serviceChargeRate)
    let settings_row = sqlx::query(
        r#"SELECT "requireOpenShift", "taxRate", "serviceChargeRate" FROM store_settings WHERE id = 1"#,
    )
    .fetch_optional(&state.db)
    .await?;

    let (require_open_shift, tax_rate, service_charge_rate) = match settings_row {
        Some(r) => (
            r.get::<bool, _>("requireOpenShift"),
            r.get::<Decimal, _>("taxRate"),
            r.get::<Decimal, _>("serviceChargeRate"),
        ),
        None => (false, Decimal::ZERO, Decimal::ZERO),
    };

    // Check for open cash session (prefer user's own session, fallback to any active open session)
    let cash_session = sqlx::query!(
        r#"
        SELECT id FROM cash_sessions
        WHERE status = 'OPEN'
        ORDER BY CASE WHEN "userId" = $1 THEN 0 ELSE 1 END, "openedAt" DESC
        LIMIT 1
        "#,
        auth.id
    )
    .fetch_optional(&state.db)
    .await?;

    let cash_session_id = cash_session.map(|s| s.id);

    if require_open_shift && cash_session_id.is_none() {
        return Err(AppError::BadRequest(
            "Shift kasir wajib dibuka terlebih dahulu sebelum melakukan transaksi. Silakan buka shift di menu Arus Kas.".to_string(),
        ));
    }

    // Start SQL transaction (authoritative price resolution + stock deduction + voucher atomic)
    let mut tx = state.db.begin().await?;

    struct ItemData {
        product_id: i32,
        variant_id: Option<i32>,
        quantity: i32,
        unit_price: Decimal,
        cost_price: Decimal,
        discount_amount: Decimal,
        pricing_mode: Option<String>,
        subtotal: Decimal,
    }

    let mut items = Vec::with_capacity(raw_parsed_items.len());
    let mut matched_wholesale_discount_ids: Vec<i32> = Vec::new();

    for raw_it in raw_parsed_items {
        // Resolve authoritative unit price, snapshot costPrice & category directly from DB
        let (db_price, db_cost_price, product_category_id): (Decimal, Decimal, Option<i32>) = if let Some(vid) = raw_it.variant_id {
            let row = sqlx::query(
                r#"
                SELECT pv.price, COALESCE(pv."costPrice", p."costPrice", 0) as cost_price, p."categoryId"
                FROM product_variants pv
                JOIN products p ON p.id = pv."productId"
                WHERE pv.id = $1 AND pv."productId" = $2 AND pv."isActive" = true AND p."isActive" = true
                "#,
            )
            .bind(vid)
            .bind(raw_it.product_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| {
                AppError::BadRequest(format!("Varian produk #{} tidak ditemukan atau nonaktif", vid))
            })?;
            (row.get("price"), row.get("cost_price"), row.get("categoryId"))
        } else {
            let row = sqlx::query(
                r#"SELECT price, COALESCE("costPrice", 0) as cost_price, "categoryId" FROM products WHERE id = $1 AND "isActive" = true"#,
            )
            .bind(raw_it.product_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| {
                AppError::BadRequest(format!(
                    "Produk #{} tidak ditemukan atau sudah dinonaktifkan",
                    raw_it.product_id
                ))
            })?;
            (row.get("price"), row.get("cost_price"), row.get("categoryId"))
        };

        // Resolve authoritative qty/bundle/buy-x-get-y/category rules (variants still inherit category promos)
        let wholesale_rules = if raw_it.variant_id.is_none() {
            sqlx::query_as::<_, WholesaleRule>(
                r#"
                SELECT id, name, "minQuantity", COALESCE("bonusQuantity", 0) AS "bonusQuantity",
                       "pricingMode", value, "unitLabel"
                FROM discounts
                WHERE (
                        (scope = 'PRODUCT_QTY' AND "productId" = $1)
                     OR ($2::int IS NOT NULL AND scope = 'CATEGORY' AND "categoryId" = $2)
                      )
                  AND "isActive" = true
                  AND "startDate" <= LOCALTIMESTAMP
                  AND ("endDate" IS NULL OR "endDate" >= LOCALTIMESTAMP)
                  AND ("maxUses" IS NULL OR "usedCount" < "maxUses")
                "#,
            )
            .bind(raw_it.product_id)
            .bind(product_category_id)
            .fetch_all(&mut *tx)
            .await?
        } else if let Some(cat_id) = product_category_id {
            sqlx::query_as::<_, WholesaleRule>(
                r#"
                SELECT id, name, "minQuantity", COALESCE("bonusQuantity", 0) AS "bonusQuantity",
                       "pricingMode", value, "unitLabel"
                FROM discounts
                WHERE scope = 'CATEGORY'
                  AND "categoryId" = $1
                  AND "isActive" = true
                  AND "startDate" <= LOCALTIMESTAMP
                  AND ("endDate" IS NULL OR "endDate" >= LOCALTIMESTAMP)
                  AND ("maxUses" IS NULL OR "usedCount" < "maxUses")
                "#,
            )
            .bind(cat_id)
            .fetch_all(&mut *tx)
            .await?
        } else {
            Vec::new()
        };

        let (wholesale_discount, matched_rule_id) =
            select_best_wholesale_discount(db_price, raw_it.quantity, &wholesale_rules);

        if let Some(rule_id) = matched_rule_id {
            if wholesale_discount > Decimal::ZERO && !matched_wholesale_discount_ids.contains(&rule_id) {
                matched_wholesale_discount_ids.push(rule_id);
            }
        }

        let line_gross = db_price * Decimal::from(raw_it.quantity);
        if wholesale_discount == Decimal::ZERO && raw_it.discount_amount > Decimal::ZERO {
            return Err(AppError::BadRequest(
                "Diskon produk/grosir pada keranjang sudah berakhir, nonaktif, atau batas pemakaiannya habis. Silakan muat ulang keranjang."
                    .to_string(),
            ));
        }
        if raw_it.discount_amount > Decimal::ZERO && (wholesale_discount - raw_it.discount_amount).abs() > Decimal::from(5) {
            return Err(AppError::BadRequest(
                "Aturan diskon produk berubah. Silakan perbarui keranjang sebelum checkout."
                    .to_string(),
            ));
        }
        let effective_item_discount = wholesale_discount;

        if effective_item_discount > line_gross {
            return Err(AppError::BadRequest(
                "Diskon item melebihi subtotal item".to_string(),
            ));
        }

        let matched_pricing_mode = if wholesale_discount > Decimal::ZERO {
            matched_rule_id.and_then(|rid| {
                wholesale_rules
                    .iter()
                    .find(|r| r.id == rid)
                    .map(|r| r.pricing_mode.clone())
            })
        } else {
            None
        };

        items.push(ItemData {
            product_id: raw_it.product_id,
            variant_id: raw_it.variant_id,
            quantity: raw_it.quantity,
            unit_price: db_price,
            cost_price: db_cost_price,
            discount_amount: effective_item_discount,
            pricing_mode: matched_pricing_mode,
            subtotal: line_gross - effective_item_discount,
        });
    }

    let calculated_total: Decimal = items.iter().map(|i| i.subtotal).sum();
    let voucher_id = raw_val.get("voucherId").and_then(|v| v.as_i64()).map(|x| x as i32);
    let voucher_code = raw_val
        .get("voucherCode")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let promo_discount_id = raw_val.get("discountId").and_then(|v| v.as_i64()).map(|x| x as i32);
    let raw_client_discount = raw_val
        .get("discountAmount")
        .and_then(parse_decimal)
        .unwrap_or(Decimal::ZERO);

    let customer_tier: Option<String> = if let Some(cid) = customer_id {
        sqlx::query_scalar::<_, String>(
            r#"SELECT "membershipTier"::text FROM customers WHERE id = $1"#,
        )
        .bind(cid)
        .fetch_optional(&mut *tx)
        .await?
    } else {
        None
    };

    enum OrderPromoRedemption {
        None,
        VoucherById(i32),
        VoucherByCode(String),
        DiscountById(i32),
    }

    #[derive(sqlx::FromRow)]
    struct VoucherOrderRow {
        id: i32,
        is_used: bool,
        expires_at: Option<chrono::NaiveDateTime>,
        discount_type: DiscountType,
        discount_value: Decimal,
        min_purchase: Decimal,
        max_discount: Option<Decimal>,
        target_tier: Option<String>,
        is_active: bool,
    }

    let now = chrono::Local::now().naive_local();
    let validate_voucher_row = |v: &VoucherOrderRow| -> Result<Decimal, AppError> {
        if v.is_used {
            return Err(AppError::BadRequest(
                "Voucher sudah terpakai".to_string(),
            ));
        }
        if let Some(exp) = v.expires_at {
            if exp < now {
                return Err(AppError::BadRequest(
                    "Voucher telah kedaluwarsa".to_string(),
                ));
            }
        }
        if !v.is_active {
            return Err(AppError::BadRequest(
                "Diskon untuk voucher ini sedang dinonaktifkan".to_string(),
            ));
        }
        if calculated_total < v.min_purchase {
            return Err(AppError::BadRequest(format!(
                "Minimal pembelian Rp {} untuk menggunakan voucher ini",
                v.min_purchase
            )));
        }
        if let Some(ref req_tier) = v.target_tier {
            let cust_rank = customer_tier.as_deref().map(tier_rank).unwrap_or(0);
            if cust_rank < tier_rank(req_tier) {
                return Err(AppError::BadRequest(format!(
                    "Voucher ini khusus untuk pelanggan Member minimal {}",
                    req_tier
                )));
            }
        }
        Ok(calculate_order_promo_amount(
            calculated_total,
            v.discount_type,
            v.discount_value,
            v.max_discount,
        ))
    };

    let validate_discount_row = |d: &Discount| -> Result<Decimal, AppError> {
        if !d.is_active {
            return Err(AppError::BadRequest("Promo transaksi sedang nonaktif".to_string()));
        }
        if let Some(end) = d.end_date {
            if end < now {
                return Err(AppError::BadRequest("Promo transaksi sudah berakhir".to_string()));
            }
        }
        if let Some(max) = d.max_uses {
            if d.used_count >= max {
                return Err(AppError::BadRequest(
                    "Batas pemakaian promo transaksi sudah habis".to_string(),
                ));
            }
        }
        if calculated_total < d.min_purchase {
            return Err(AppError::BadRequest(format!(
                "Minimal pembelian Rp {} untuk menggunakan promo '{}'",
                d.min_purchase, d.name
            )));
        }
        if let Some(ref req_tier) = d.target_tier {
            let cust_rank = customer_tier.as_deref().map(tier_rank).unwrap_or(0);
            if cust_rank < tier_rank(req_tier) {
                return Err(AppError::BadRequest(format!(
                    "Promo '{}' khusus untuk pelanggan Member minimal {}",
                    d.name, req_tier
                )));
            }
        }
        Ok(calculate_order_promo_amount(
            calculated_total,
            d.discount_type,
            d.value,
            d.max_discount,
        ))
    };

    let (discount_amount, promo_redemption) = if let Some(vid) = voucher_id {
        let v = sqlx::query_as::<_, VoucherOrderRow>(
            r#"
            SELECT v.id, v."isUsed" as is_used, v."expiresAt" as expires_at,
                   d.type as discount_type, d.value as discount_value, d."minPurchase" as min_purchase,
                   d."maxDiscount" as max_discount, d."targetTier" as target_tier, d."isActive" as is_active
            FROM vouchers v
            JOIN discounts d ON v."discountId" = d.id
            WHERE v.id = $1
            LIMIT 1
            "#,
        )
        .bind(vid)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::BadRequest("Voucher tidak ditemukan".to_string()))?;

        let amt = validate_voucher_row(&v)?;
        (amt, OrderPromoRedemption::VoucherById(v.id))
    } else if let Some(ref vcode) = voucher_code {
        let maybe_v = sqlx::query_as::<_, VoucherOrderRow>(
            r#"
            SELECT v.id, v."isUsed" as is_used, v."expiresAt" as expires_at,
                   d.type as discount_type, d.value as discount_value, d."minPurchase" as min_purchase,
                   d."maxDiscount" as max_discount, d."targetTier" as target_tier, d."isActive" as is_active
            FROM vouchers v
            JOIN discounts d ON v."discountId" = d.id
            WHERE UPPER(v.code) = UPPER($1)
            LIMIT 1
            "#,
        )
        .bind(vcode)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(v) = maybe_v {
            let amt = validate_voucher_row(&v)?;
            (amt, OrderPromoRedemption::VoucherByCode(vcode.clone()))
        } else {
            let d = sqlx::query_as::<_, Discount>(
                r#"
                SELECT id, name, type, value, "minPurchase", code, scope, "productId", "categoryId",
                       "minQuantity", "bonusQuantity", "pricingMode", "unitLabel",
                       "maxDiscount", "autoApply", "targetTier", "startDate", "endDate",
                       "isActive", "maxUses", "usedCount", "createdAt", "updatedAt"
                FROM discounts
                WHERE UPPER(code) = UPPER($1) AND scope = 'ORDER'
                LIMIT 1
                "#,
            )
            .bind(vcode)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::BadRequest("Kode promo atau voucher tidak valid".to_string()))?;

            let amt = validate_discount_row(&d)?;
            (amt, OrderPromoRedemption::DiscountById(d.id))
        }
    } else if let Some(did) = promo_discount_id {
        let d = sqlx::query_as::<_, Discount>(
            r#"
            SELECT id, name, type, value, "minPurchase", code, scope, "productId", "categoryId",
                   "minQuantity", "bonusQuantity", "pricingMode", "unitLabel",
                   "maxDiscount", "autoApply", "targetTier", "startDate", "endDate",
                   "isActive", "maxUses", "usedCount", "createdAt", "updatedAt"
            FROM discounts
            WHERE id = $1 AND scope = 'ORDER'
            LIMIT 1
            "#,
        )
        .bind(did)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::BadRequest("Promo transaksi tidak ditemukan".to_string()))?;

        let amt = validate_discount_row(&d)?;
        (amt, OrderPromoRedemption::DiscountById(d.id))
    } else if raw_client_discount > Decimal::ZERO {
        return Err(AppError::BadRequest(
            "Diskon transaksi tidak valid atau tidak terdaftar di aturan promo/voucher."
                .to_string(),
        ));
    } else {
        (Decimal::ZERO, OrderPromoRedemption::None)
    };

    if discount_amount < Decimal::ZERO || discount_amount > calculated_total {
        return Err(AppError::BadRequest(
            "Nominal diskon transaksi tidak valid".to_string(),
        ));
    }

    let after_discount = calculated_total - discount_amount;
    let tax_amount = if tax_rate > Decimal::ZERO {
        ((after_discount * tax_rate) / Decimal::from(100))
            .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
    } else {
        Decimal::ZERO
    };
    let service_charge_amount = if service_charge_rate > Decimal::ZERO {
        ((after_discount * service_charge_rate) / Decimal::from(100))
            .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
    } else {
        Decimal::ZERO
    };
    let final_price = after_discount + tax_amount + service_charge_amount;

    struct PaymentData {
        method: String,
        amount: Decimal,
        change: Decimal,
        reference: Option<String>,
    }

    let mut payments = Vec::new();
    if let Some(p_arr) = raw_val.get("payments").and_then(|v| v.as_array()) {
        for p in p_arr {
            let mut method = p
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("CASH")
                .to_uppercase();
            if method == "TRANSFER" {
                method = "EWALLET".to_string();
            }
            if !matches!(method.as_str(), "CASH" | "QRIS" | "CARD" | "EWALLET" | "KASBON") {
                return Err(AppError::BadRequest(format!(
                    "Metode pembayaran '{}' tidak valid",
                    method
                )));
            }
            let amount = p.get("amount").and_then(parse_decimal).unwrap_or(final_price);
            let change = p.get("change").and_then(parse_decimal).unwrap_or(Decimal::ZERO);
            if amount < Decimal::ZERO || change < Decimal::ZERO {
                return Err(AppError::BadRequest(
                    "Nominal pembayaran dan kembalian tidak boleh negatif".to_string(),
                ));
            }
            let reference = p
                .get("reference")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            payments.push(PaymentData {
                method,
                amount,
                change,
                reference,
            });
        }
    } else if let Some(m) = raw_val.get("method").and_then(|v| v.as_str()) {
        let mut method = m.to_uppercase();
        if method == "TRANSFER" {
            method = "EWALLET".to_string();
        }
        if !matches!(method.as_str(), "CASH" | "QRIS" | "CARD" | "EWALLET" | "KASBON") {
            return Err(AppError::BadRequest(format!(
                "Metode pembayaran '{}' tidak valid",
                method
            )));
        }
        let amount = raw_val
            .get("paid")
            .or_else(|| raw_val.get("amount"))
            .and_then(parse_decimal)
            .unwrap_or(final_price);
        let change = raw_val
            .get("change")
            .and_then(parse_decimal)
            .unwrap_or(Decimal::ZERO);
        if amount < Decimal::ZERO || change < Decimal::ZERO {
            return Err(AppError::BadRequest(
                "Nominal pembayaran dan kembalian tidak boleh negatif".to_string(),
            ));
        }
        payments.push(PaymentData {
            method,
            amount,
            change,
            reference: None,
        });
    }

    if payments.is_empty() {
        return Err(AppError::BadRequest(
            "Data pembayaran tidak boleh kosong".to_string(),
        ));
    }

    // Server-authoritative payment sufficiency check & change normalization
    let total_paid: Decimal = payments.iter().map(|p| p.amount).sum();
    if total_paid < final_price {
        return Err(AppError::BadRequest(format!(
            "Nominal pembayaran (Rp {}) kurang dari total tagihan (Rp {})",
            total_paid, final_price
        )));
    }
    if payments.len() == 1 {
        if payments[0].method == "CASH" {
            payments[0].change = payments[0].amount - final_price;
        } else {
            payments[0].amount = final_price;
            payments[0].change = Decimal::ZERO;
        }
    } else {
        let total_net: Decimal = payments.iter().map(|p| p.amount - p.change).sum();
        if total_net < final_price {
            return Err(AppError::BadRequest(
                "Total pembayaran bersih kurang dari total tagihan".to_string(),
            ));
        }
    }

    // Validate KASBON requirements (requires customer & creditLimit check)
    let kasbon_amount: Decimal = payments
        .iter()
        .filter(|p| p.method == "KASBON")
        .map(|p| p.amount - p.change)
        .sum();
    if kasbon_amount > Decimal::ZERO {
        let cid = customer_id.ok_or_else(|| {
            AppError::BadRequest(
                "Transaksi Kasbon / Piutang wajib memilih Pelanggan terlebih dahulu".to_string(),
            )
        })?;
        let credit_limit: Decimal = sqlx::query_scalar(
            r#"SELECT COALESCE("creditLimit", 0) FROM customers WHERE id = $1 FOR UPDATE"#,
        )
        .bind(cid)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or(Decimal::ZERO);

        if credit_limit > Decimal::ZERO {
            let current_debt: Decimal = sqlx::query_scalar(
                r#"SELECT COALESCE(SUM("remainingAmount"), 0) FROM customer_debts WHERE "customerId" = $1 AND status NOT IN ('PAID', 'CANCELLED')"#,
            )
            .bind(cid)
            .fetch_one(&mut *tx)
            .await?;

            if current_debt + kasbon_amount > credit_limit {
                return Err(AppError::BadRequest(format!(
                    "Melebihi batas limit kasbon pelanggan (Limit: Rp {}, Piutang aktif: Rp {}, Tambahan: Rp {})",
                    credit_limit, current_debt, kasbon_amount
                )));
            }
        }
    }

    // 1. Insert Sale
    let sale_row = sqlx::query(
        r#"
        INSERT INTO sales (
            "receiptNumber", date, "totalPrice", "discountAmount", "finalPrice",
            status, notes, "customerId", "userId", "cashSessionId", "idempotencyKey", "createdAt", "updatedAt"
        )
        VALUES ($1, NOW(), $2, $3, $4, 'COMPLETED', $5, $6, $7, $8, $9, NOW(), NOW())
        RETURNING id, "receiptNumber", date, "totalPrice", "discountAmount", "finalPrice", status, "createdAt"
        "#
    )
    .bind(&receipt_number)
    .bind(calculated_total)
    .bind(discount_amount)
    .bind(final_price)
    .bind(notes)
    .bind(customer_id)
    .bind(auth.id)
    .bind(cash_session_id)
    .bind(&idempotency_key)
    .fetch_one(&mut *tx)
    .await?;

    let sale_id: i32 = sale_row.get("id");
    let sale_date: chrono::NaiveDateTime = sale_row.get("date");

    // 2. Insert Sale Details (with historical costPrice snapshot) & Deduct Stock
    for item in &items {
        sqlx::query(
            r#"
            INSERT INTO sale_details ("saleId", "productId", "variantId", quantity, "unitPrice", "costPrice", "discountAmount", "pricingMode", subtotal)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#
        )
        .bind(sale_id)
        .bind(item.product_id)
        .bind(item.variant_id)
        .bind(item.quantity)
        .bind(item.unit_price)
        .bind(item.cost_price)
        .bind(item.discount_amount)
        .bind(&item.pricing_mode)
        .bind(item.subtotal)
        .execute(&mut *tx)
        .await?;

        // Decrement product stock with guard (prevent negative stock)
        let update_result = sqlx::query(
            r#"
            UPDATE products
            SET stock = stock - $1, "updatedAt" = NOW()
            WHERE id = $2 AND stock >= $1
            "#
        )
        .bind(item.quantity)
        .bind(item.product_id)
        .execute(&mut *tx)
        .await?;

        if update_result.rows_affected() == 0 {
            // Find product name and available stock to return clear error
            let prod_info = sqlx::query(
                r#"SELECT name, stock FROM products WHERE id = $1"#
            )
            .bind(item.product_id)
            .fetch_optional(&mut *tx)
            .await?;

            let err_msg = match prod_info {
                Some(p) => {
                    let p_name: String = p.get("name");
                    let p_stock: i32 = p.get("stock");
                    format!("Stok untuk '{}' tidak mencukupi (sisa: {}, diminta: {})", p_name, p_stock, item.quantity)
                }
                None => format!("Produk dengan ID {} tidak ditemukan", item.product_id),
            };
            return Err(AppError::BadRequest(err_msg));
        }

        // Stock movement record
        sqlx::query(
            r#"
            INSERT INTO stock_movements ("productId", type, quantity, reason, reference, "userId")
            VALUES ($1, 'SALE', $2, 'Sale checkout', $3, $4)
            "#
        )
        .bind(item.product_id)
        .bind(-item.quantity)
        .bind(&receipt_number)
        .bind(auth.id)
        .execute(&mut *tx)
        .await?;

        // FEFO deduction from active product_batches (earliest expiryDate first)
        let mut to_deduct = item.quantity;
        let batches = sqlx::query(
            r#"
            SELECT id, "remainingQuantity"
            FROM product_batches
            WHERE "productId" = $1 AND "remainingQuantity" > 0
            ORDER BY "expiryDate" ASC, id ASC
            FOR UPDATE
            "#,
        )
        .bind(item.product_id)
        .fetch_all(&mut *tx)
        .await?;

        for b in batches {
            if to_deduct <= 0 {
                break;
            }
            let bid: i32 = b.get("id");
            let rem: i32 = b.get("remainingQuantity");
            let take = rem.min(to_deduct);
            sqlx::query(r#"UPDATE product_batches SET "remainingQuantity" = "remainingQuantity" - $1 WHERE id = $2"#)
                .bind(take)
                .bind(bid)
                .execute(&mut *tx)
                .await?;
            to_deduct -= take;
        }
    }

    // 3. Insert Payments
    for p in &payments {
        sqlx::query(
            r#"
            INSERT INTO payments ("saleId", method, amount, change, reference)
            VALUES ($1, $2::"PaymentMethod", $3, $4, $5)
            "#
        )
        .bind(sale_id)
        .bind(&p.method)
        .bind(p.amount)
        .bind(p.change)
        .bind(&p.reference)
        .execute(&mut *tx)
        .await?;
    }

    // 3b. Record Customer Debt (Kasbon) if paid via KASBON
    if kasbon_amount > Decimal::ZERO {
        if let Some(cid) = customer_id {
            let due_date = raw_val
                .get("dueDate")
                .and_then(|v| v.as_str())
                .and_then(|s| chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
                .unwrap_or_else(|| chrono::Local::now().date_naive() + chrono::Duration::days(14));
            let dp_paid = (final_price - kasbon_amount).max(Decimal::ZERO);
            let debt_status = if dp_paid > Decimal::ZERO { "PARTIAL" } else { "UNPAID" };

            sqlx::query(
                r#"
                INSERT INTO customer_debts ("customerId", "saleId", "totalAmount", "paidAmount", "remainingAmount", status, "dueDate", notes, "createdAt", "updatedAt")
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW())
                "#,
            )
            .bind(cid)
            .bind(sale_id)
            .bind(final_price)
            .bind(dp_paid)
            .bind(kasbon_amount)
            .bind(debt_status)
            .bind(due_date)
            .bind(format!("Kasbon dari transaksi {}", receipt_number))
            .execute(&mut *tx)
            .await?;
        }
    }

    // 4. Update Customer Points & Total Spent if customer exists
    if let Some(cust_id) = customer_id {
        // Calculate points: 1 point per 10,000
        let added_points = (final_price / Decimal::from(10000)).to_string().parse::<f64>().unwrap_or(0.0) as i32;

        sqlx::query(
            r#"
            UPDATE customers
            SET "loyaltyPoints" = "loyaltyPoints" + $1,
                "totalSpent" = "totalSpent" + $2,
                "updatedAt" = NOW()
            WHERE id = $3
            "#
        )
        .bind(added_points)
        .bind(final_price)
        .bind(cust_id)
        .execute(&mut *tx)
        .await?;
    }

    // 5. Atomically redeem Voucher or increment Promo Discount usage inside transaction
    match promo_redemption {
        OrderPromoRedemption::VoucherById(vid) => {
            let res = sqlx::query(
                r#"
                UPDATE vouchers
                SET "isUsed" = true, "usedAt" = NOW()
                WHERE id = $1 AND "isUsed" = false AND ("expiresAt" IS NULL OR "expiresAt" > NOW())
                "#,
            )
            .bind(vid)
            .execute(&mut *tx)
            .await?;

            if res.rows_affected() == 0 {
                return Err(AppError::BadRequest(
                    "Voucher sudah terpakai atau telah kedaluwarsa".to_string(),
                ));
            }
        }
        OrderPromoRedemption::VoucherByCode(vcode) => {
            let res = sqlx::query(
                r#"
                UPDATE vouchers
                SET "isUsed" = true, "usedAt" = NOW()
                WHERE UPPER(code) = UPPER($1) AND "isUsed" = false AND ("expiresAt" IS NULL OR "expiresAt" > NOW())
                "#,
            )
            .bind(&vcode)
            .execute(&mut *tx)
            .await?;

            if res.rows_affected() == 0 {
                return Err(AppError::BadRequest(
                    "Voucher sudah terpakai atau telah kedaluwarsa".to_string(),
                ));
            }
        }
        OrderPromoRedemption::DiscountById(did) => {
            let res = sqlx::query(
                r#"
                UPDATE discounts
                SET "usedCount" = "usedCount" + 1, "updatedAt" = NOW()
                WHERE id = $1
                  AND "isActive" = true
                  AND ("maxUses" IS NULL OR "usedCount" < "maxUses")
                  AND ("endDate" IS NULL OR "endDate" >= LOCALTIMESTAMP)
                "#,
            )
            .bind(did)
            .execute(&mut *tx)
            .await?;

            if res.rows_affected() == 0 {
                return Err(AppError::BadRequest(
                    "Promo sudah mencapai batas pemakaian atau tidak aktif".to_string(),
                ));
            }
        }
        OrderPromoRedemption::None => {}
    }

    // 5b. Increment usage counter for matched item/category discount rules atomically
    for rule_id in matched_wholesale_discount_ids {
        let res = sqlx::query(
            r#"
            UPDATE discounts
            SET "usedCount" = "usedCount" + 1, "updatedAt" = NOW()
            WHERE id = $1
              AND "isActive" = true
              AND ("maxUses" IS NULL OR "usedCount" < "maxUses")
              AND ("endDate" IS NULL OR "endDate" >= LOCALTIMESTAMP)
            "#,
        )
        .bind(rule_id)
        .execute(&mut *tx)
        .await?;

        if res.rows_affected() == 0 {
            return Err(AppError::BadRequest(
                "Batas pemakaian promo grosir/item baru saja habis".to_string(),
            ));
        }
    }

    // 6. Audit Log
    sqlx::query(
        r#"
        INSERT INTO audit_logs ("userId", action, entity, "entityId", details)
        VALUES ($1, 'CREATE_SALE', 'Sale', $2, $3)
        "#
    )
    .bind(auth.id)
    .bind(sale_id)
    .bind(json!({ "receiptNumber": receipt_number, "finalPrice": final_price }).to_string())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(json!({
        "id": sale_id,
        "receiptNumber": receipt_number,
        "date": sale_date,
        "totalPrice": calculated_total,
        "discountAmount": discount_amount,
        "taxRate": tax_rate,
        "taxAmount": tax_amount,
        "serviceChargeRate": service_charge_rate,
        "serviceChargeAmount": service_charge_amount,
        "finalPrice": final_price,
        "status": "COMPLETED",
        "message": "Sale created successfully"
    })))
}

pub async fn get_sales(
    State(state): State<SharedState>,
    auth: AuthUser,
    Query(filter): Query<SalesFilter>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&[
        "transaction.view_own",
        "void.transaction",
        "refund.process",
        "report.view",
        "transaction.create",
    ])?;

    let can_view_all = auth.has_permission(&["report.view", "void.transaction", "refund.process"]);
    let scoped_user_id: Option<i32> = if can_view_all { None } else { Some(auth.id) };

    let limit = filter.limit.unwrap_or(20).clamp(1, 200);
    let offset = filter.offset.unwrap_or(0).max(0);
    let status_filter = filter.status.filter(|s| !s.trim().is_empty());
    let start_ts: Option<chrono::NaiveDateTime> = filter
        .start_date
        .as_deref()
        .and_then(|s| chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .and_then(|d| d.and_hms_opt(0, 0, 0));
    let end_exclusive_ts: Option<chrono::NaiveDateTime> = filter
        .end_date
        .as_deref()
        .and_then(|s| chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok())
        .and_then(|d| (d + chrono::Duration::days(1)).and_hms_opt(0, 0, 0));

    let rows = sqlx::query(
        r#"
        SELECT s.id, s."receiptNumber", s.date, s."totalPrice", s."discountAmount",
               s."finalPrice", s.status::text, s.notes, s."createdAt",
               CASE WHEN c.id IS NOT NULL THEN json_build_object('name', c.name) ELSE NULL END as customer,
               CASE WHEN u.id IS NOT NULL THEN json_build_object('name', u.name) ELSE NULL END as "user",
               COALESCE(
                 json_agg(
                   json_build_object('id', p.id, 'method', p.method::text, 'amount', p.amount, 'change', p.change)
                 ) FILTER (WHERE p.id IS NOT NULL),
                 '[]'::json
               ) as payments,
               (SELECT COUNT(*)::int FROM sale_details sd WHERE sd."saleId" = s.id) as item_count
        FROM sales s
        LEFT JOIN customers c ON s."customerId" = c.id
        LEFT JOIN users u ON s."userId" = u.id
        LEFT JOIN payments p ON s.id = p."saleId"
        WHERE ($1::text IS NULL OR s.status = $1::"SaleStatus")
          AND ($2::int IS NULL OR s."userId" = $2)
          AND ($3::timestamp IS NULL OR s.date >= $3)
          AND ($4::timestamp IS NULL OR s.date < $4)
        GROUP BY s.id, c.id, u.id
        ORDER BY s.id DESC
        LIMIT $5 OFFSET $6
        "#,
    )
    .bind(&status_filter)
    .bind(scoped_user_id)
    .bind(start_ts)
    .bind(end_exclusive_ts)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;

    let total_count = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*)
        FROM sales s
        WHERE ($1::text IS NULL OR s.status = $1::"SaleStatus")
          AND ($2::int IS NULL OR s."userId" = $2)
          AND ($3::timestamp IS NULL OR s.date >= $3)
          AND ($4::timestamp IS NULL OR s.date < $4)
        "#,
    )
    .bind(&status_filter)
    .bind(scoped_user_id)
    .bind(start_ts)
    .bind(end_exclusive_ts)
    .fetch_one(&state.db)
    .await
    .unwrap_or(0);

    let mut sales_list = Vec::new();
    for row in rows {
        sales_list.push(json!({
            "id": row.get::<i32, _>("id"),
            "receiptNumber": row.get::<String, _>("receiptNumber"),
            "date": row.get::<chrono::NaiveDateTime, _>("date"),
            "totalPrice": row.get::<Decimal, _>("totalPrice"),
            "discountAmount": row.get::<Decimal, _>("discountAmount"),
            "finalPrice": row.get::<Decimal, _>("finalPrice"),
            "status": row.get::<String, _>("status"),
            "notes": row.get::<Option<String>, _>("notes"),
            "customer": row.get::<Option<Value>, _>("customer"),
            "user": row.get::<Option<Value>, _>("user"),
            "payments": row.get::<Value, _>("payments"),
            "_count": { "details": row.get::<i32, _>("item_count") }
        }));
    }

    Ok(Json(json!({
        "sales": sales_list,
        "total": total_count
    })))
}

pub async fn get_sale(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&[
        "transaction.view_own",
        "void.transaction",
        "refund.process",
        "report.view",
        "transaction.create",
    ])?;

    let sale_row = sqlx::query(
        r#"
        SELECT s.id, s."userId", s."receiptNumber", s.date, s."totalPrice", s."discountAmount",
               s."finalPrice", s.status::text, s.notes, s."refundReason", s."createdAt",
               CASE WHEN c.id IS NOT NULL THEN
                 json_build_object('id', c.id, 'name', c.name, 'phone', c.phone, 'email', c.email, 'loyaltyPoints', c."loyaltyPoints")
               ELSE NULL END as customer,
               CASE WHEN u.id IS NOT NULL THEN
                 json_build_object('id', u.id, 'name', u.name)
               ELSE NULL END as "user"
        FROM sales s
        LEFT JOIN customers c ON s."customerId" = c.id
        LEFT JOIN users u ON s."userId" = u.id
        WHERE s.id = $1
        "#
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Sale not found".to_string()))?;

    let can_view_all = auth.has_permission(&["report.view", "void.transaction", "refund.process"]);
    let sale_owner_id: Option<i32> = sale_row.get("userId");
    if !can_view_all && sale_owner_id != Some(auth.id) {
        return Err(AppError::Forbidden(
            "Anda hanya dapat melihat transaksi milik sendiri".to_string(),
        ));
    }

    // Details with product
    let details_rows = sqlx::query(
        r#"
        SELECT sd.id, sd."productId", sd."variantId", sd.quantity, sd."unitPrice", sd."discountAmount", sd."pricingMode", sd.subtotal,
               json_build_object('id', p.id, 'name', p.name, 'sku', p.sku, 'price', p.price) as product,
               CASE WHEN v.id IS NOT NULL THEN
                 json_build_object('id', v.id, 'name', v.name, 'price', v.price)
               ELSE NULL END as variant
        FROM sale_details sd
        JOIN products p ON sd."productId" = p.id
        LEFT JOIN product_variants v ON sd."variantId" = v.id
        WHERE sd."saleId" = $1
        "#
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;

    let mut details = Vec::new();
    for d in details_rows {
        details.push(json!({
            "id": d.get::<i32, _>("id"),
            "productId": d.get::<i32, _>("productId"),
            "variantId": d.get::<Option<i32>, _>("variantId"),
            "quantity": d.get::<i32, _>("quantity"),
            "unitPrice": d.get::<Decimal, _>("unitPrice"),
            "discountAmount": d.get::<Decimal, _>("discountAmount"),
            "pricingMode": d.get::<Option<String>, _>("pricingMode"),
            "subtotal": d.get::<Decimal, _>("subtotal"),
            "product": d.get::<Value, _>("product"),
            "variant": d.get::<Option<Value>, _>("variant"),
        }));
    }

    // Payments
    let payments_rows = sqlx::query(
        r#"
        SELECT id, method::text, amount, change, reference
        FROM payments
        WHERE "saleId" = $1
        "#
    )
    .bind(id)
    .fetch_all(&state.db)
    .await?;

    let mut payments = Vec::new();
    for p in payments_rows {
        payments.push(json!({
            "id": p.get::<i32, _>("id"),
            "method": p.get::<String, _>("method"),
            "amount": p.get::<Decimal, _>("amount"),
            "change": p.get::<Decimal, _>("change"),
            "reference": p.get::<Option<String>, _>("reference"),
        }));
    }

    Ok(Json(json!({
        "id": sale_row.get::<i32, _>("id"),
        "receiptNumber": sale_row.get::<String, _>("receiptNumber"),
        "date": sale_row.get::<chrono::NaiveDateTime, _>("date"),
        "totalPrice": sale_row.get::<Decimal, _>("totalPrice"),
        "discountAmount": sale_row.get::<Decimal, _>("discountAmount"),
        "finalPrice": sale_row.get::<Decimal, _>("finalPrice"),
        "status": sale_row.get::<String, _>("status"),
        "notes": sale_row.get::<Option<String>, _>("notes"),
        "refundReason": sale_row.get::<Option<String>, _>("refundReason"),
        "customer": sale_row.get::<Option<Value>, _>("customer"),
        "user": sale_row.get::<Option<Value>, _>("user"),
        "details": details,
        "payments": payments
    })))
}

/// Reconciles stock, variant stock, FEFO batches, customer loyalty/totalSpent, and kasbon debts on void/refund.
async fn reverse_sale_effects_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    sale_id: i32,
    customer_id: Option<i32>,
    final_price: Decimal,
    receipt_number: &str,
    reason_prefix: &str,
    reason: &str,
    actor_user_id: i32,
) -> Result<(), AppError> {
    // 1. Check and cancel linked kasbon debt if any
    let linked_debts = sqlx::query(
        r#"
        SELECT id, "paidAmount", status
        FROM customer_debts
        WHERE "saleId" = $1 AND status != 'CANCELLED'
        FOR UPDATE
        "#,
    )
    .bind(sale_id)
    .fetch_all(&mut **tx)
    .await?;

    for d in linked_debts {
        let debt_id: i32 = d.get("id");
        let paid_amount: Decimal = d.get("paidAmount");
        if paid_amount > Decimal::ZERO {
            return Err(AppError::BadRequest(format!(
                "Transaksi ini memiliki kasbon #{} yang sudah dicicil (Rp {}). Selesaikan rekonsiliasi piutang terlebih dahulu.",
                debt_id, paid_amount
            )));
        }
        sqlx::query(
            r#"
            UPDATE customer_debts
            SET status = 'CANCELLED', "remainingAmount" = 0,
                notes = CONCAT(COALESCE(notes, ''), ' [', $1, ': ', $2, ']'),
                "updatedAt" = NOW()
            WHERE id = $3
            "#,
        )
        .bind(reason_prefix)
        .bind(reason)
        .bind(debt_id)
        .execute(&mut **tx)
        .await?;
    }

    // 2. Restore product stock, variant stock, stock_movements, and FEFO batches
    let details = sqlx::query(
        r#"SELECT "productId", "variantId", quantity FROM sale_details WHERE "saleId" = $1"#,
    )
    .bind(sale_id)
    .fetch_all(&mut **tx)
    .await?;

    for d in details {
        let product_id: i32 = d.get("productId");
        let variant_id: Option<i32> = d.get("variantId");
        let qty: i32 = d.get("quantity");

        sqlx::query!(
            r#"UPDATE products SET stock = stock + $1, "updatedAt" = NOW() WHERE id = $2"#,
            qty,
            product_id
        )
        .execute(&mut **tx)
        .await?;

        if let Some(vid) = variant_id {
            sqlx::query(
                r#"UPDATE product_variants SET stock = stock + $1, "updatedAt" = NOW() WHERE id = $2"#,
            )
            .bind(qty)
            .bind(vid)
            .execute(&mut **tx)
            .await?;
        }

        // Restore FEFO batch remainingQuantity up to original batch capacity (earliest expiry first)
        let mut to_restore = qty;
        let batches = sqlx::query(
            r#"
            SELECT id, quantity, "remainingQuantity"
            FROM product_batches
            WHERE "productId" = $1 AND "remainingQuantity" < quantity
            ORDER BY "expiryDate" ASC, id ASC
            FOR UPDATE
            "#,
        )
        .bind(product_id)
        .fetch_all(&mut **tx)
        .await?;

        for b in batches {
            if to_restore <= 0 {
                break;
            }
            let bid: i32 = b.get("id");
            let cap: i32 = b.get("quantity");
            let rem: i32 = b.get("remainingQuantity");
            let add_back = (cap - rem).min(to_restore);
            if add_back > 0 {
                sqlx::query(
                    r#"UPDATE product_batches SET "remainingQuantity" = "remainingQuantity" + $1 WHERE id = $2"#,
                )
                .bind(add_back)
                .bind(bid)
                .execute(&mut **tx)
                .await?;
                to_restore -= add_back;
            }
        }

        sqlx::query!(
            r#"
            INSERT INTO stock_movements ("productId", type, quantity, reason, reference, "userId")
            VALUES ($1, 'REFUND', $2, $3, $4, $5)
            "#,
            product_id,
            qty,
            format!("{}: {}", reason_prefix, reason),
            receipt_number,
            actor_user_id
        )
        .execute(&mut **tx)
        .await?;
    }

    // 3. Reverse customer loyaltyPoints & totalSpent safely (floor at 0)
    if let Some(cid) = customer_id {
        let rev_points = (final_price / Decimal::from(10000))
            .to_string()
            .parse::<f64>()
            .unwrap_or(0.0) as i32;

        sqlx::query(
            r#"
            UPDATE customers
            SET "loyaltyPoints" = GREATEST(0, "loyaltyPoints" - $1),
                "totalSpent" = GREATEST(0, "totalSpent" - $2),
                "updatedAt" = NOW()
            WHERE id = $3
            "#,
        )
        .bind(rev_points)
        .bind(final_price)
        .bind(cid)
        .execute(&mut **tx)
        .await?;
    }

    Ok(())
}

pub async fn void_sale(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
    Json(payload): Json<ReasonPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["void.transaction"])?;

    let mut tx = state.db.begin().await?;

    // Atomic status transition inside transaction to prevent double-void / double-stock-restore
    let updated_row = sqlx::query(
        r#"
        UPDATE sales
        SET status = 'VOIDED', "refundReason" = $1, "updatedAt" = NOW()
        WHERE id = $2 AND status = 'COMPLETED'
        RETURNING "receiptNumber", "finalPrice", "customerId"
        "#,
    )
    .bind(&payload.reason)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;

    let updated_row = match updated_row {
        Some(r) => r,
        None => {
            let exists = sqlx::query_scalar::<_, i32>("SELECT id FROM sales WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
            if exists.is_none() {
                return Err(AppError::NotFound("Sale not found".to_string()));
            }
            return Err(AppError::BadRequest(
                "Only completed sales can be voided".to_string(),
            ));
        }
    };

    let receipt_number: String = updated_row.get("receiptNumber");
    let final_price: Decimal = updated_row.get("finalPrice");
    let customer_id: Option<i32> = updated_row.get("customerId");

    reverse_sale_effects_tx(
        &mut tx,
        id,
        customer_id,
        final_price,
        &receipt_number,
        "Void",
        &payload.reason,
        auth.id,
    )
    .await?;

    // Record audit log for VOID
    sqlx::query(
        r#"
        INSERT INTO audit_logs ("userId", action, entity, "entityId", details)
        VALUES ($1, 'VOID', 'Sale', $2, $3)
        "#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(
        json!({
            "receiptNumber": receipt_number,
            "finalPrice": final_price,
            "reason": payload.reason
        })
        .to_string(),
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(json!({ "message": "Sale voided successfully" })))
}

pub async fn refund_sale(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
    Json(payload): Json<ReasonPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["refund.process"])?;

    let mut tx = state.db.begin().await?;

    // Atomic status transition inside transaction to prevent double-refund / double-stock-restore
    let updated_row = sqlx::query(
        r#"
        UPDATE sales
        SET status = 'REFUNDED', "refundReason" = $1, "updatedAt" = NOW()
        WHERE id = $2 AND status = 'COMPLETED'
        RETURNING "receiptNumber", "finalPrice", "customerId"
        "#,
    )
    .bind(&payload.reason)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;

    let updated_row = match updated_row {
        Some(r) => r,
        None => {
            let exists = sqlx::query_scalar::<_, i32>("SELECT id FROM sales WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
            if exists.is_none() {
                return Err(AppError::NotFound("Sale not found".to_string()));
            }
            return Err(AppError::BadRequest(
                "Only completed sales can be refunded".to_string(),
            ));
        }
    };

    let receipt_number: String = updated_row.get("receiptNumber");
    let final_price: Decimal = updated_row.get("finalPrice");
    let customer_id: Option<i32> = updated_row.get("customerId");

    reverse_sale_effects_tx(
        &mut tx,
        id,
        customer_id,
        final_price,
        &receipt_number,
        "Refund",
        &payload.reason,
        auth.id,
    )
    .await?;

    // Record audit log for REFUND
    sqlx::query(
        r#"
        INSERT INTO audit_logs ("userId", action, entity, "entityId", details)
        VALUES ($1, 'REFUND', 'Sale', $2, $3)
        "#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(
        json!({
            "receiptNumber": receipt_number,
            "finalPrice": final_price,
            "reason": payload.reason
        })
        .to_string(),
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(json!({ "message": "Sale refunded successfully" })))
}
