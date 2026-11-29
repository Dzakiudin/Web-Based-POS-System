use crate::{
    error::AppError,
    middleware::auth::AuthUser,
    models::{CreateCustomerRequest, Customer, UpdateCustomerRequest},
    state::SharedState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};
use sqlx::Row;

pub async fn get_customers(
    State(state): State<SharedState>,
    auth: AuthUser,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&[
        "customer.select",
        "customer.manage",
        "transaction.create",
        "report.view",
    ])?;

    let rows = sqlx::query(
        r#"
        SELECT c.id, c.name, c.email, c.address, c.phone, c."loyaltyPoints",
               c."membershipTier"::text as "membershipTier", c."totalSpent",
               c."createdAt", c."updatedAt",
               COUNT(s.id) as sales_count
        FROM customers c
        LEFT JOIN sales s ON c.id = s."customerId"
        WHERE COALESCE(c."isActive", true) = true
        GROUP BY c.id
        ORDER BY c.name ASC
        "#,
    )
    .fetch_all(&state.db)
    .await?;

    let mut list = Vec::new();
    for r in rows {
        list.push(json!({
            "id": r.get::<i32, _>("id"),
            "name": r.get::<String, _>("name"),
            "email": r.get::<Option<String>, _>("email"),
            "address": r.get::<Option<String>, _>("address"),
            "phone": r.get::<Option<String>, _>("phone"),
            "loyaltyPoints": r.get::<i32, _>("loyaltyPoints"),
            "membershipTier": r.get::<String, _>("membershipTier"),
            "totalSpent": r.get::<rust_decimal::Decimal, _>("totalSpent"),
            "createdAt": r.get::<chrono::NaiveDateTime, _>("createdAt"),
            "updatedAt": r.get::<chrono::NaiveDateTime, _>("updatedAt"),
            "_count": {
                "sales": r.get::<i64, _>("sales_count")
            }
        }));
    }

    Ok(Json(json!(list)))
}

pub async fn get_customer(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<Customer>, AppError> {
    auth.require_permission(&[
        "customer.select",
        "customer.manage",
        "transaction.create",
        "report.view",
    ])?;

    let customer = sqlx::query_as::<_, Customer>(
        r#"
        SELECT id, name, email, address, phone, "loyaltyPoints", "membershipTier"::text as "membershipTier", "totalSpent", "createdAt", "updatedAt"
        FROM customers
        WHERE id = $1 AND COALESCE("isActive", true) = true
        "#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Customer not found".to_string()))?;

    Ok(Json(customer))
}

pub async fn create_customer(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<CreateCustomerRequest>,
) -> Result<Json<Customer>, AppError> {
    auth.require_permission(&["customer.manage", "customer.select", "transaction.create"])?;

    let name = payload.name.trim().to_string();
    if name.is_empty() || name.len() > 120 {
        return Err(AppError::BadRequest(
            "Nama pelanggan wajib diisi (maks 120 karakter)".to_string(),
        ));
    }

    let customer = sqlx::query_as::<_, Customer>(
        r#"
        INSERT INTO customers (name, email, phone, address, "loyaltyPoints", "membershipTier", "totalSpent", "isActive", "updatedAt")
        VALUES ($1, $2, $3, $4, 0, 'BRONZE'::"MembershipTier", 0, true, NOW())
        RETURNING id, name, email, address, phone, "loyaltyPoints", "membershipTier"::text as "membershipTier", "totalSpent", "createdAt", "updatedAt"
        "#,
    )
    .bind(&name)
    .bind(payload.email)
    .bind(payload.phone)
    .bind(payload.address)
    .fetch_one(&state.db)
    .await?;

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'CREATE', 'Customer', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(customer.id)
    .bind(json!({ "name": customer.name }).to_string())
    .execute(&state.db)
    .await
    {
        tracing::warn!("Failed to write audit log for create_customer: {:?}", e);
    }

    Ok(Json(customer))
}

pub async fn update_customer(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
    Json(payload): Json<UpdateCustomerRequest>,
) -> Result<Json<Customer>, AppError> {
    auth.require_permission(&["customer.manage"])?;

    if let Some(ref n) = payload.name {
        let trimmed = n.trim();
        if trimmed.is_empty() || trimmed.len() > 120 {
            return Err(AppError::BadRequest(
                "Nama pelanggan wajib diisi (maks 120 karakter)".to_string(),
            ));
        }
    }

    let customer = sqlx::query_as::<_, Customer>(
        r#"
        UPDATE customers
        SET name = COALESCE($1, name),
            email = COALESCE($2, email),
            phone = COALESCE($3, phone),
            address = COALESCE($4, address),
            "updatedAt" = NOW()
        WHERE id = $5 AND COALESCE("isActive", true) = true
        RETURNING id, name, email, address, phone, "loyaltyPoints", "membershipTier"::text as "membershipTier", "totalSpent", "createdAt", "updatedAt"
        "#,
    )
    .bind(payload.name.map(|s| s.trim().to_string()))
    .bind(payload.email)
    .bind(payload.phone)
    .bind(payload.address)
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Customer not found".to_string()))?;

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'UPDATE', 'Customer', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(customer.id)
    .bind(json!({ "name": customer.name }).to_string())
    .execute(&state.db)
    .await
    {
        tracing::warn!("Failed to write audit log for update_customer: {:?}", e);
    }

    Ok(Json(customer))
}

pub async fn delete_customer(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["customer.manage"])?;

    // Guard financial integrity: never delete/deactivate a customer who still has unpaid kasbon
    let unpaid_debts: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM customer_debts WHERE "customerId" = $1 AND status != 'PAID'"#,
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;

    if unpaid_debts > 0 {
        return Err(AppError::BadRequest(
            "Pelanggan masih memiliki kasbon aktif yang belum lunas dan tidak dapat dihapus".to_string(),
        ));
    }

    // Soft delete to preserve sales history & debt payment ledger
    let rows_affected = sqlx::query(
        r#"UPDATE customers SET "isActive" = false, "updatedAt" = NOW() WHERE id = $1 AND COALESCE("isActive", true) = true"#,
    )
    .bind(id)
    .execute(&state.db)
    .await?
    .rows_affected();

    if rows_affected == 0 {
        return Err(AppError::NotFound("Customer not found".to_string()));
    }

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'DELETE', 'Customer', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(json!({ "status": "DEACTIVATED" }).to_string())
    .execute(&state.db)
    .await
    {
        tracing::warn!("Failed to write audit log for delete_customer: {:?}", e);
    }

    Ok(Json(json!({ "message": "Customer deleted successfully" })))
}
