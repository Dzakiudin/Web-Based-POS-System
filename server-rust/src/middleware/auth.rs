use crate::{error::AppError, state::SharedState};
use axum::{
    async_trait,
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use jsonwebtoken::{decode, DecodingKey, Validation};
use serde::{Deserialize, Serialize};

use sqlx::Row;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Claims {
    pub id: i32,
    pub username: String,
    pub role: String,
    pub permissions: Vec<String>,
    pub exp: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: i32,
    #[allow(dead_code)]
    pub username: String,
    pub role: String,
    pub permissions: Vec<String>,
}

impl AuthUser {
    pub fn require_permission(&self, perms: &[&str]) -> Result<(), AppError> {
        if self.role == "OWNER" {
            return Ok(());
        }

        let has_perm = perms.iter().any(|&p| self.permissions.iter().any(|user_p| user_p == p));
        if has_perm {
            Ok(())
        } else {
            Err(AppError::Forbidden("Insufficient permissions".to_string()))
        }
    }

    pub fn has_permission(&self, perms: &[&str]) -> bool {
        self.require_permission(perms).is_ok()
    }
}

#[async_trait]
impl FromRequestParts<SharedState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &SharedState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok());

        let token = match auth_header {
            Some(header) if header.starts_with("Bearer ") => &header[7..],
            _ => {
                return Err(AppError::Unauthorized(
                    "Access denied. No token provided.".to_string(),
                ))
            }
        };

        let mut validation = Validation::default();
        validation.validate_exp = true; // Enforce token expiration for security
        let token_data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(state.jwt_secret.as_bytes()),
            &validation,
        )
        .map_err(|e| match e.kind() {
            jsonwebtoken::errors::ErrorKind::ExpiredSignature => {
                AppError::Unauthorized("Sesi login telah kedaluwarsa. Silakan login kembali.".to_string())
            }
            _ => AppError::Unauthorized("Token otentikasi tidak valid.".to_string()),
        })?;

        // Verify user is still active and synchronize current role/permissions from DB
        let user_row = sqlx::query(
            r#"
            SELECT u."isActive",
                   COALESCE(r.name, 'CASHIER') as role_name,
                   COALESCE(
                     json_agg(DISTINCT p.name) FILTER (WHERE p.name IS NOT NULL),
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
        .bind(token_data.claims.id)
        .fetch_optional(&state.db)
        .await?;

        let row = match user_row {
            Some(r) => r,
            None => {
                return Err(AppError::Unauthorized(
                    "Akun tidak ditemukan. Silakan login kembali.".to_string(),
                ))
            }
        };

        let is_active: bool = row.get("isActive");
        if !is_active {
            return Err(AppError::Unauthorized(
                "Akun telah dinonaktifkan. Silakan hubungi administrator.".to_string(),
            ));
        }

        let live_role: String = row.get("role_name");
        let perms_val: serde_json::Value = row.get("permissions");
        let live_permissions: Vec<String> =
            serde_json::from_value(perms_val).unwrap_or(token_data.claims.permissions);

        Ok(AuthUser {
            id: token_data.claims.id,
            username: token_data.claims.username,
            role: live_role,
            permissions: live_permissions,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_role_bypasses_permission_checks() {
        let owner = AuthUser {
            id: 1,
            username: "admin".to_string(),
            role: "OWNER".to_string(),
            permissions: vec![],
        };
        assert!(owner.require_permission(&["role.manage"]).is_ok());
        assert!(owner.has_permission(&["any.permission"]));
    }

    #[test]
    fn cashier_role_enforces_exact_permission_list() {
        let cashier = AuthUser {
            id: 2,
            username: "kasir1".to_string(),
            role: "CASHIER".to_string(),
            permissions: vec!["transaction.create".to_string(), "transaction.view_own".to_string()],
        };
        assert!(cashier.require_permission(&["transaction.create"]).is_ok());
        assert!(cashier.require_permission(&["report.view", "transaction.view_own"]).is_ok());
        assert!(cashier.require_permission(&["role.manage"]).is_err());
        assert!(cashier.require_permission(&["customer.manage"]).is_err());
        assert!(!cashier.has_permission(&["void.transaction"]));
    }
}
