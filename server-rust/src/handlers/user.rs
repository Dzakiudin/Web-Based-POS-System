use crate::{
    error::AppError,
    middleware::auth::AuthUser,
    models::{CreateUserRequest, UpdateUserRequest, UserResponse},
    state::SharedState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

#[derive(Debug, Deserialize)]
pub struct ResetPasswordRequest {
    #[serde(rename = "newPassword")]
    pub new_password: String,
}

pub async fn get_users(
    State(state): State<SharedState>,
    auth: AuthUser,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["user.manage", "user.create_cashier"])?;

    let rows = sqlx::query(
        r#"
        SELECT u.id, u.name, u.username, u.email, u.phone, u."isActive", u."createdAt",
               r.name as role_name,
               COALESCE(
                 json_agg(DISTINCT p.name) FILTER (WHERE p.name IS NOT NULL),
                 '[]'::json
               ) as permissions,
               (SELECT COUNT(*) FROM sales s WHERE s."userId" = u.id) as sales_count,
               (SELECT COUNT(*) FROM cash_sessions cs WHERE cs."userId" = u.id) as cash_sessions_count
        FROM users u
        LEFT JOIN roles r ON u."roleId" = r.id
        LEFT JOIN role_permissions rp ON r.id = rp."roleId"
        LEFT JOIN permissions p ON rp."permissionId" = p.id
        GROUP BY u.id, r.name
        ORDER BY u.id ASC
        "#,
    )
    .fetch_all(&state.db)
    .await?;

    let mut users = Vec::new();
    for row in rows {
        let perms_val: Value = row.get("permissions");
        let permissions: Vec<String> = serde_json::from_value(perms_val).unwrap_or_default();
        let role = row.get::<Option<String>, _>("role_name").unwrap_or_else(|| "CASHIER".to_string());
        users.push(json!({
            "id": row.get::<i32, _>("id"),
            "name": row.get::<String, _>("name"),
            "username": row.get::<String, _>("username"),
            "email": row.get::<Option<String>, _>("email"),
            "phone": row.get::<Option<String>, _>("phone"),
            "role": role,
            "permissions": permissions,
            "isActive": row.get::<bool, _>("isActive"),
            "createdAt": row.get::<chrono::NaiveDateTime, _>("createdAt"),
            "_count": {
                "sales": row.get::<i64, _>("sales_count"),
                "cashSessions": row.get::<i64, _>("cash_sessions_count")
            }
        }));
    }

    Ok(Json(json!(users)))
}

pub async fn get_user(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<UserResponse>, AppError> {
    auth.require_permission(&["user.manage", "user.create_cashier"])?;

    let row = sqlx::query(
        r#"
        SELECT u.id, u.name, u.username, u.email, u.phone, u."isActive", u."createdAt",
               r.name as role_name,
               COALESCE(
                 json_agg(p.name) FILTER (WHERE p.name IS NOT NULL),
                 '[]'::json
               ) as permissions
        FROM users u
        LEFT JOIN roles r ON u."roleId" = r.id
        LEFT JOIN role_permissions rp ON r.id = rp."roleId"
        LEFT JOIN permissions p ON rp."permissionId" = p.id
        WHERE u.id = $1
        GROUP BY u.id, r.name
        "#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    let perms_val: Value = row.get("permissions");
    let permissions: Vec<String> = serde_json::from_value(perms_val).unwrap_or_default();

    Ok(Json(UserResponse {
        id: row.get("id"),
        name: row.get("name"),
        username: row.get("username"),
        email: row.get("email"),
        phone: row.get("phone"),
        role: row.get::<Option<String>, _>("role_name").unwrap_or_else(|| "KASIR".to_string()),
        permissions,
        is_active: row.get("isActive"),
        created_at: row.get("createdAt"),
    }))
}

fn is_privileged_role(role_name: &str) -> bool {
    matches!(role_name.trim().to_uppercase().as_str(), "OWNER" | "ADMIN")
}

async fn hash_secret_blocking(plain: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || bcrypt::hash(plain, 10))
        .await
        .map_err(|_| AppError::Internal("Password hashing task failed".to_string()))?
        .map_err(AppError::from)
}

pub async fn create_user(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<CreateUserRequest>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["role.manage", "user.manage", "user.create_cashier"])?;

    let name = payload.name.trim().to_string();
    let username = payload.username.trim().to_string();
    if name.is_empty() || username.is_empty() {
        return Err(AppError::BadRequest(
            "Nama dan username wajib diisi".to_string(),
        ));
    }
    if payload.password.len() < 6 {
        return Err(AppError::BadRequest(
            "Password minimal 6 karakter".to_string(),
        ));
    }

    let existing = sqlx::query!("SELECT id FROM users WHERE username = $1", username)
        .fetch_optional(&state.db)
        .await?;

    if existing.is_some() {
        return Err(AppError::BadRequest("Username already exists".to_string()));
    }

    // Resolve target role safely: NEVER silently default to role_id=1 (OWNER)
    let (role_id, target_role_name): (i32, String) = if let Some(req_role_id) = payload.role_id {
        let row = sqlx::query("SELECT id, name FROM roles WHERE id = $1")
            .bind(req_role_id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::BadRequest("Role tidak ditemukan".to_string()))?;
        (row.get("id"), row.get("name"))
    } else {
        let row = sqlx::query(
            "SELECT id, name FROM roles WHERE UPPER(name) IN ('CASHIER', 'KASIR') ORDER BY id ASC LIMIT 1",
        )
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::BadRequest("Role CASHIER default tidak ditemukan".to_string()))?;
        (row.get("id"), row.get("name"))
    };

    if is_privileged_role(&target_role_name) && !auth.has_permission(&["role.manage"]) {
        return Err(AppError::Forbidden(
            "Anda tidak memiliki izin untuk membuat akun OWNER atau ADMIN".to_string(),
        ));
    }

    let hashed = hash_secret_blocking(payload.password).await?;
    let hashed_pin = match payload.pin.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(pin_plain) => Some(hash_secret_blocking(pin_plain.to_string()).await?),
        None => None,
    };

    let user = sqlx::query!(
        r#"
        INSERT INTO users (name, username, password, email, phone, pin, "roleId", "isActive", "updatedAt")
        VALUES ($1, $2, $3, $4, $5, $6, $7, true, NOW())
        RETURNING id, name, username
        "#,
        name,
        username,
        hashed,
        payload.email,
        payload.phone,
        hashed_pin,
        role_id
    )
    .fetch_one(&state.db)
    .await?;

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'CREATE', 'User', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(user.id)
    .bind(json!({ "name": user.name, "username": user.username, "role": target_role_name }).to_string())
    .execute(&state.db)
    .await
    {
        tracing::warn!("Failed to write audit log for create_user: {:?}", e);
    }

    Ok(Json(json!({
        "id": user.id,
        "name": user.name,
        "username": user.username,
        "message": "User created successfully"
    })))
}

pub async fn update_user(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
    Json(payload): Json<UpdateUserRequest>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["role.manage", "user.manage", "user.create_cashier"])?;

    let target_row = sqlx::query(
        r#"
        SELECT u.id, COALESCE(r.name, 'CASHIER') as role_name
        FROM users u
        LEFT JOIN roles r ON u."roleId" = r.id
        WHERE u.id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    let current_target_role: String = target_row.get("role_name");
    let can_manage_roles = auth.has_permission(&["role.manage"]);

    // Prevent modifying privileged accounts without role.manage
    if is_privileged_role(&current_target_role) && !can_manage_roles {
        return Err(AppError::Forbidden(
            "Anda tidak memiliki izin untuk mengubah akun OWNER atau ADMIN".to_string(),
        ));
    }

    // Prevent self-role-escalation or non-admin role assignment to OWNER/ADMIN
    if let Some(new_role_id) = payload.role_id {
        if id == auth.id && !can_manage_roles {
            return Err(AppError::Forbidden(
                "Anda tidak dapat mengubah role akun sendiri".to_string(),
            ));
        }
        let new_role_name: String = sqlx::query_scalar("SELECT name FROM roles WHERE id = $1")
            .bind(new_role_id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::BadRequest("Role target tidak ditemukan".to_string()))?;

        if is_privileged_role(&new_role_name) && !can_manage_roles {
            return Err(AppError::Forbidden(
                "Anda tidak memiliki izin untuk menetapkan role OWNER atau ADMIN".to_string(),
            ));
        }
    }

    if payload.is_active == Some(false) && id == auth.id {
        return Err(AppError::BadRequest(
            "Anda tidak dapat menonaktifkan akun Anda sendiri".to_string(),
        ));
    }

    let hashed_pin = match payload.pin.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(pin_plain) => Some(hash_secret_blocking(pin_plain.to_string()).await?),
        None => None,
    };

    let row = sqlx::query!(
        r#"
        UPDATE users
        SET name = COALESCE($1, name),
            email = COALESCE($2, email),
            phone = COALESCE($3, phone),
            pin = COALESCE($4, pin),
            "roleId" = COALESCE($5, "roleId"),
            "isActive" = COALESCE($6, "isActive"),
            "updatedAt" = NOW()
        WHERE id = $7
        RETURNING id, name, username
        "#,
        payload.name,
        payload.email,
        payload.phone,
        hashed_pin,
        payload.role_id,
        payload.is_active,
        id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'UPDATE', 'User', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(row.id)
    .bind(json!({ "name": row.name, "roleId": payload.role_id, "isActive": payload.is_active }).to_string())
    .execute(&state.db)
    .await
    {
        tracing::warn!("Failed to write audit log for update_user: {:?}", e);
    }

    Ok(Json(json!({
        "id": row.id,
        "name": row.name,
        "message": "User updated successfully"
    })))
}

pub async fn delete_user(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["role.manage"])?;

    if id == auth.id {
        return Err(AppError::BadRequest(
            "Anda tidak dapat menonaktifkan akun Anda sendiri".to_string(),
        ));
    }

    // Prevent deactivating the last active OWNER
    let target_role: Option<String> = sqlx::query_scalar(
        r#"SELECT r.name FROM users u LEFT JOIN roles r ON u."roleId" = r.id WHERE u.id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .flatten();

    if target_role.as_deref().map(|r| r.eq_ignore_ascii_case("OWNER")).unwrap_or(false) {
        let active_owners: i64 = sqlx::query_scalar(
            r#"SELECT COUNT(*) FROM users u JOIN roles r ON u."roleId" = r.id WHERE UPPER(r.name) = 'OWNER' AND u."isActive" = true"#,
        )
        .fetch_one(&state.db)
        .await?;
        if active_owners <= 1 {
            return Err(AppError::BadRequest(
                "Tidak dapat menonaktifkan satu-satunya akun OWNER aktif".to_string(),
            ));
        }
    }

    let rows_affected = sqlx::query!(
        r#"
        UPDATE users
        SET "isActive" = false, "updatedAt" = NOW()
        WHERE id = $1
        "#,
        id
    )
    .execute(&state.db)
    .await?
    .rows_affected();

    if rows_affected == 0 {
        return Err(AppError::NotFound("User not found".to_string()));
    }

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'DELETE', 'User', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(json!({ "status": "DEACTIVATED" }).to_string())
    .execute(&state.db)
    .await
    {
        tracing::warn!("Failed to write audit log for delete_user: {:?}", e);
    }

    Ok(Json(json!({ "message": "User deactivated successfully" })))
}

pub async fn reset_password(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(id): Path<i32>,
    Json(payload): Json<ResetPasswordRequest>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["role.manage", "user.manage", "user.reset_pin"])?;

    if payload.new_password.len() < 6 {
        return Err(AppError::BadRequest(
            "Password baru minimal 6 karakter".to_string(),
        ));
    }

    let target_role: String = sqlx::query_scalar(
        r#"SELECT COALESCE(r.name, 'CASHIER') FROM users u LEFT JOIN roles r ON u."roleId" = r.id WHERE u.id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    if is_privileged_role(&target_role) && !auth.has_permission(&["role.manage"]) {
        return Err(AppError::Forbidden(
            "Anda tidak memiliki izin untuk mereset password akun OWNER atau ADMIN".to_string(),
        ));
    }

    let hashed = hash_secret_blocking(payload.new_password).await?;

    let rows_affected = sqlx::query!(
        r#"
        UPDATE users
        SET password = $1, "updatedAt" = NOW()
        WHERE id = $2
        "#,
        hashed,
        id
    )
    .execute(&state.db)
    .await?
    .rows_affected();

    if rows_affected == 0 {
        return Err(AppError::NotFound("User not found".to_string()));
    }

    if let Err(e) = sqlx::query(
        r#"INSERT INTO audit_logs ("userId", action, entity, "entityId", details) VALUES ($1, 'RESET_PASSWORD', 'User', $2, $3)"#,
    )
    .bind(auth.id)
    .bind(id)
    .bind(json!({ "targetRole": target_role }).to_string())
    .execute(&state.db)
    .await
    {
        tracing::warn!("Failed to write audit log for reset_password: {:?}", e);
    }

    Ok(Json(json!({ "message": "Password reset successfully" })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privileged_role_detection_is_case_insensitive() {
        assert!(is_privileged_role("OWNER"));
        assert!(is_privileged_role("owner"));
        assert!(is_privileged_role(" Admin "));
        assert!(!is_privileged_role("CASHIER"));
        assert!(!is_privileged_role("KASIR"));
        assert!(!is_privileged_role("MANAGER"));
    }
}
