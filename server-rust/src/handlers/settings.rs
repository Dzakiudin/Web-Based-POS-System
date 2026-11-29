use crate::{
    error::AppError,
    middleware::auth::AuthUser,
    state::SharedState,
};
use axum::{
    extract::{Multipart, Path, State},
    Json,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentAccount {
    pub bank: String,
    pub account_number: String,
    pub account_name: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreSettingsPayload {
    pub app_name: String,
    pub store_name: String,
    pub address: String,
    pub phone: String,
    pub footer_line1: String,
    pub footer_line2: String,
    pub paper_width: String,
    pub payment_accounts: Vec<PaymentAccount>,
    pub require_open_shift: bool,
    pub tax_rate: Decimal,
    pub service_charge_rate: Decimal,
    #[serde(default)]
    pub ai_provider: Option<String>,
    #[serde(default)]
    pub ai_api_key: Option<String>,
    #[serde(default)]
    pub ai_model: Option<String>,
    #[serde(default)]
    pub ai_base_url: Option<String>,
    #[serde(default)]
    pub telegram_bot_token: Option<String>,
    #[serde(default)]
    pub telegram_chat_id: Option<String>,
    #[serde(default)]
    pub telegram_notify_shift_close: Option<bool>,
    #[serde(default)]
    pub telegram_notify_anomaly: Option<bool>,
    #[serde(default)]
    pub owner_whatsapp: Option<String>,
}

fn mask_secret(opt: &Option<String>) -> Option<String> {
    opt.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let chars: Vec<char> = s.chars().collect();
            if chars.len() <= 4 {
                "••••".to_string()
            } else {
                let tail: String = chars[chars.len() - 4..].iter().collect();
                format!("••••••••{}", tail)
            }
        })
}

fn is_masked_placeholder(val: &str) -> bool {
    val.contains('•') || val.starts_with("****")
}

/// Validates custom AI base URL against SSRF (allows only HTTPS public hosts for cloud providers,
/// and only explicit loopback localhost/127.0.0.1 for local Ollama).
pub fn validate_ai_base_url(provider: &str, raw_url: &Option<String>) -> Result<Option<String>, AppError> {
    let Some(u) = raw_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };

    let parsed = reqwest::Url::parse(u)
        .map_err(|_| AppError::BadRequest("Format AI Base URL tidak valid".to_string()))?;

    let scheme = parsed.scheme();
    let host = parsed
        .host_str()
        .ok_or_else(|| AppError::BadRequest("AI Base URL harus memiliki host yang valid".to_string()))?
        .to_lowercase();

    if provider == "ollama" {
        if !matches!(scheme, "http" | "https") {
            return Err(AppError::BadRequest(
                "URL Ollama harus menggunakan http:// atau https://".to_string(),
            ));
        }
        let is_local = host == "localhost" || host == "127.0.0.1" || host == "::1" || host == "[::1]";
        if !is_local {
            return Err(AppError::BadRequest(
                "Untuk keamanan, Ollama Base URL hanya diizinkan ke localhost / 127.0.0.1".to_string(),
            ));
        }
        return Ok(Some(u.trim_end_matches('/').to_string()));
    }

    if scheme != "https" {
        return Err(AppError::BadRequest(
            "AI Base URL untuk provider cloud wajib menggunakan HTTPS".to_string(),
        ));
    }

    if host == "localhost" || host.ends_with(".local") || host.ends_with(".internal") {
        return Err(AppError::BadRequest(
            "AI Base URL tidak boleh mengarah ke host internal/lokal".to_string(),
        ));
    }

    if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<std::net::IpAddr>() {
        let is_forbidden_ip = match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_private()
                    || v4.is_loopback()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
                    || v4.is_multicast()
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
        if is_forbidden_ip {
            return Err(AppError::BadRequest(
                "AI Base URL tidak boleh mengarah ke alamat IP privat/loopback/metadata".to_string(),
            ));
        }
    }

    Ok(Some(u.trim_end_matches('/').to_string()))
}

/// Detects actual image format from file magic bytes (never trusts client MIME/extension alone).
pub fn detect_image_magic_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("png");
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("jpg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    None
}

fn default_payment_accounts() -> Value {
    json!([
        { "bank": "BCA", "accountNumber": "8830192831", "accountName": "POS Store Official" },
        { "bank": "Mandiri", "accountNumber": "137001928312", "accountName": "POS Store Official" },
        { "bank": "GoPay / OVO / Dana", "accountNumber": "081234567890", "accountName": "POS Store" }
    ])
}

/// Public branding endpoint (accessible before login so Login page & browser tab show real appName & logo)
pub async fn get_public_settings(
    State(state): State<SharedState>,
) -> Result<Json<Value>, AppError> {
    let row = sqlx::query(
        r#"
        SELECT "appName", "storeName", "logoUrl"
        FROM store_settings
        WHERE id = 1
        "#,
    )
    .fetch_optional(&state.db)
    .await?;

    match row {
        Some(r) => Ok(Json(json!({
            "appName": r.get::<String, _>("appName"),
            "storeName": r.get::<String, _>("storeName"),
            "logoUrl": r.get::<Option<String>, _>("logoUrl"),
        }))),
        None => Ok(Json(json!({
            "appName": "POS System",
            "storeName": "POS SYSTEM STORE",
            "logoUrl": null,
        }))),
    }
}

pub async fn get_store_settings(
    State(state): State<SharedState>,
    auth: AuthUser,
) -> Result<Json<Value>, AppError> {
    let is_admin = auth.role == "OWNER"
        || auth.role == "ADMIN"
        || auth.permissions.iter().any(|p| p == "role.manage" || p == "product.crud");

    let row = sqlx::query(
        r#"
        SELECT "appName", "storeName", address, phone, "footerLine1", "footerLine2",
               "paperWidth", "logoUrl", "qrisImageUrl", "paymentAccounts",
               "requireOpenShift", "taxRate", "serviceChargeRate",
               "aiProvider", "aiApiKey", "aiModel", "aiBaseUrl",
               "telegramBotToken", "telegramChatId", "telegramNotifyShiftClose",
               "telegramNotifyAnomaly", "ownerWhatsapp"
        FROM store_settings
        WHERE id = 1
        "#,
    )
    .fetch_optional(&state.db)
    .await?;

    match row {
        Some(r) => {
            let ai_key: Option<String> = r.get("aiApiKey");
            let tg_token: Option<String> = r.get("telegramBotToken");
            Ok(Json(json!({
                "appName": r.get::<String, _>("appName"),
                "storeName": r.get::<String, _>("storeName"),
                "address": r.get::<String, _>("address"),
                "phone": r.get::<String, _>("phone"),
                "footerLine1": r.get::<String, _>("footerLine1"),
                "footerLine2": r.get::<String, _>("footerLine2"),
                "paperWidth": r.get::<String, _>("paperWidth"),
                "logoUrl": r.get::<Option<String>, _>("logoUrl"),
                "qrisImageUrl": r.get::<Option<String>, _>("qrisImageUrl"),
                "paymentAccounts": r.get::<Value, _>("paymentAccounts"),
                "requireOpenShift": r.get::<bool, _>("requireOpenShift"),
                "taxRate": r.get::<Decimal, _>("taxRate"),
                "serviceChargeRate": r.get::<Decimal, _>("serviceChargeRate"),
                "aiProvider": r.get::<String, _>("aiProvider"),
                "aiApiKey": Value::Null,
                "aiApiKeyMasked": if is_admin { mask_secret(&ai_key) } else { None },
                "hasAiApiKey": ai_key.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false),
                "aiModel": r.get::<String, _>("aiModel"),
                "aiBaseUrl": r.get::<Option<String>, _>("aiBaseUrl"),
                "telegramBotToken": Value::Null,
                "telegramBotTokenMasked": if is_admin { mask_secret(&tg_token) } else { None },
                "hasTelegramBotToken": tg_token.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false),
                "telegramChatId": if is_admin { r.get::<Option<String>, _>("telegramChatId") } else { None },
                "telegramNotifyShiftClose": r.get::<bool, _>("telegramNotifyShiftClose"),
                "telegramNotifyAnomaly": r.get::<bool, _>("telegramNotifyAnomaly"),
                "ownerWhatsapp": r.get::<Option<String>, _>("ownerWhatsapp"),
            })))
        }
        None => Ok(Json(json!({
            "appName": "POS System",
            "storeName": "POS SYSTEM STORE",
            "address": "Jl. Jendral Sudirman Kav. 52, Jakarta",
            "phone": "(021) 5299-1000",
            "footerLine1": "Terima kasih atas kunjungan Anda!",
            "footerLine2": "Barang yang dibeli tidak dapat ditukar",
            "paperWidth": "80mm",
            "logoUrl": null,
            "qrisImageUrl": null,
            "paymentAccounts": default_payment_accounts(),
            "requireOpenShift": false,
            "taxRate": 0,
            "serviceChargeRate": 0,
            "aiProvider": "local",
            "aiApiKey": null,
            "hasAiApiKey": false,
            "aiModel": "gemini-2.5-flash",
            "aiBaseUrl": null,
            "telegramBotToken": null,
            "hasTelegramBotToken": false,
            "telegramChatId": null,
            "telegramNotifyShiftClose": false,
            "telegramNotifyAnomaly": false,
            "ownerWhatsapp": null,
        }))),
    }
}

pub async fn update_store_settings(
    State(state): State<SharedState>,
    auth: AuthUser,
    Json(payload): Json<StoreSettingsPayload>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["role.manage", "product.crud"])?;

    let app_name = payload.app_name.trim().to_string();
    let store_name = payload.store_name.trim().to_string();
    let address = payload.address.trim().to_string();
    let phone = payload.phone.trim().to_string();
    let footer_line1 = payload.footer_line1.trim().to_string();
    let footer_line2 = payload.footer_line2.trim().to_string();
    let paper_width = if payload.paper_width == "58mm" {
        "58mm".to_string()
    } else {
        "80mm".to_string()
    };

    if app_name.is_empty() || app_name.len() > 60 {
        return Err(AppError::BadRequest(
            "Nama aplikasi wajib diisi (maksimal 60 karakter)".to_string(),
        ));
    }
    if store_name.is_empty() || store_name.len() > 80 {
        return Err(AppError::BadRequest(
            "Nama toko wajib diisi (maksimal 80 karakter)".to_string(),
        ));
    }
    if address.len() > 200 || phone.len() > 40 || footer_line1.len() > 140 || footer_line2.len() > 140 {
        return Err(AppError::BadRequest(
            "Panjang teks profil toko melebihi batas maksimal".to_string(),
        ));
    }
    if payload.tax_rate < Decimal::ZERO || payload.tax_rate > Decimal::from(100) {
        return Err(AppError::BadRequest(
            "Tarif pajak (PPN) harus antara 0% sampai 100%".to_string(),
        ));
    }
    if payload.service_charge_rate < Decimal::ZERO || payload.service_charge_rate > Decimal::from(100) {
        return Err(AppError::BadRequest(
            "Tarif biaya layanan harus antara 0% sampai 100%".to_string(),
        ));
    }
    if payload.payment_accounts.len() > 20 {
        return Err(AppError::BadRequest(
            "Maksimal 20 rekening / akun pembayaran".to_string(),
        ));
    }

    let cleaned_accounts: Vec<PaymentAccount> = payload
        .payment_accounts
        .into_iter()
        .filter_map(|acc| {
            let bank = acc.bank.trim().to_string();
            let account_number = acc.account_number.trim().to_string();
            let account_name = acc.account_name.trim().to_string();
            if bank.is_empty() || account_number.is_empty() {
                None
            } else {
                Some(PaymentAccount {
                    bank: bank.chars().take(50).collect(),
                    account_number: account_number.chars().take(60).collect(),
                    account_name: account_name.chars().take(80).collect(),
                })
            }
        })
        .collect();

    let accounts_json = serde_json::to_value(&cleaned_accounts).unwrap_or_else(|_| json!([]));

    let ai_provider = match payload
        .ai_provider
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .as_deref()
    {
        Some("gemini") => "gemini".to_string(),
        Some("openai") => "openai".to_string(),
        Some("ollama") => "ollama".to_string(),
        _ => "local".to_string(),
    };
    let ai_api_key = payload
        .ai_api_key
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !is_masked_placeholder(s));
    let ai_model = payload
        .ai_model
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "gemini-2.5-flash".to_string());
    let ai_base_url = validate_ai_base_url(&ai_provider, &payload.ai_base_url)?;
    let telegram_bot_token = payload
        .telegram_bot_token
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !is_masked_placeholder(s));
    let telegram_chat_id = payload
        .telegram_chat_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let telegram_notify_shift_close = payload.telegram_notify_shift_close.unwrap_or(false);
    let telegram_notify_anomaly = payload.telegram_notify_anomaly.unwrap_or(false);
    let owner_whatsapp = payload
        .owner_whatsapp
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let row = sqlx::query(
        r#"
        INSERT INTO store_settings (
            id, "appName", "storeName", address, phone, "footerLine1", "footerLine2",
            "paperWidth", "paymentAccounts", "requireOpenShift", "taxRate", "serviceChargeRate",
            "aiProvider", "aiApiKey", "aiModel", "aiBaseUrl",
            "telegramBotToken", "telegramChatId", "telegramNotifyShiftClose",
            "telegramNotifyAnomaly", "ownerWhatsapp", "updatedAt"
        )
        VALUES (1, $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, NOW())
        ON CONFLICT (id) DO UPDATE SET
            "appName" = EXCLUDED."appName",
            "storeName" = EXCLUDED."storeName",
            address = EXCLUDED.address,
            phone = EXCLUDED.phone,
            "footerLine1" = EXCLUDED."footerLine1",
            "footerLine2" = EXCLUDED."footerLine2",
            "paperWidth" = EXCLUDED."paperWidth",
            "paymentAccounts" = EXCLUDED."paymentAccounts",
            "requireOpenShift" = EXCLUDED."requireOpenShift",
            "taxRate" = EXCLUDED."taxRate",
            "serviceChargeRate" = EXCLUDED."serviceChargeRate",
            "aiProvider" = EXCLUDED."aiProvider",
            "aiApiKey" = COALESCE(EXCLUDED."aiApiKey", store_settings."aiApiKey"),
            "aiModel" = EXCLUDED."aiModel",
            "aiBaseUrl" = EXCLUDED."aiBaseUrl",
            "telegramBotToken" = COALESCE(EXCLUDED."telegramBotToken", store_settings."telegramBotToken"),
            "telegramChatId" = EXCLUDED."telegramChatId",
            "telegramNotifyShiftClose" = EXCLUDED."telegramNotifyShiftClose",
            "telegramNotifyAnomaly" = EXCLUDED."telegramNotifyAnomaly",
            "ownerWhatsapp" = EXCLUDED."ownerWhatsapp",
            "updatedAt" = NOW()
        RETURNING "logoUrl", "qrisImageUrl", "aiApiKey", "telegramBotToken"
        "#,
    )
    .bind(&app_name)
    .bind(&store_name)
    .bind(&address)
    .bind(&phone)
    .bind(&footer_line1)
    .bind(&footer_line2)
    .bind(&paper_width)
    .bind(&accounts_json)
    .bind(payload.require_open_shift)
    .bind(payload.tax_rate)
    .bind(payload.service_charge_rate)
    .bind(&ai_provider)
    .bind(&ai_api_key)
    .bind(&ai_model)
    .bind(&ai_base_url)
    .bind(&telegram_bot_token)
    .bind(&telegram_chat_id)
    .bind(telegram_notify_shift_close)
    .bind(telegram_notify_anomaly)
    .bind(&owner_whatsapp)
    .fetch_one(&state.db)
    .await?;

    let logo_url: Option<String> = row.get("logoUrl");
    let qris_image_url: Option<String> = row.get("qrisImageUrl");
    let saved_ai_key: Option<String> = row.get("aiApiKey");
    let saved_tg_token: Option<String> = row.get("telegramBotToken");

    let _ = sqlx::query(
        r#"
        INSERT INTO audit_logs ("userId", action, entity, "entityId", details)
        VALUES ($1, 'UPDATE', 'StoreSettings', 1, $2)
        "#,
    )
    .bind(auth.id)
    .bind(
        json!({
            "name": app_name,
            "paperWidth": paper_width,
            "taxRate": payload.tax_rate,
            "serviceChargeRate": payload.service_charge_rate,
            "aiProvider": ai_provider,
            "telegramNotifyShiftClose": telegram_notify_shift_close
        })
        .to_string(),
    )
    .execute(&state.db)
    .await;

    Ok(Json(json!({
        "appName": app_name,
        "storeName": store_name,
        "address": address,
        "phone": phone,
        "footerLine1": footer_line1,
        "footerLine2": footer_line2,
        "paperWidth": paper_width,
        "logoUrl": logo_url,
        "qrisImageUrl": qris_image_url,
        "paymentAccounts": accounts_json,
        "requireOpenShift": payload.require_open_shift,
        "taxRate": payload.tax_rate,
        "serviceChargeRate": payload.service_charge_rate,
        "aiProvider": ai_provider,
        "aiApiKey": Value::Null,
        "aiApiKeyMasked": mask_secret(&saved_ai_key),
        "hasAiApiKey": saved_ai_key.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false),
        "aiModel": ai_model,
        "aiBaseUrl": ai_base_url,
        "telegramBotToken": Value::Null,
        "telegramBotTokenMasked": mask_secret(&saved_tg_token),
        "hasTelegramBotToken": saved_tg_token.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false),
        "telegramChatId": telegram_chat_id,
        "telegramNotifyShiftClose": telegram_notify_shift_close,
        "telegramNotifyAnomaly": telegram_notify_anomaly,
        "ownerWhatsapp": owner_whatsapp,
        "message": "Pengaturan aplikasi berhasil disimpan"
    })))
}

fn remove_old_upload_file(uploads_dir: &str, old_url: Option<String>) {
    if let Some(url) = old_url {
        if let Some(filename) = url.strip_prefix("/uploads/") {
            if !filename.contains("..") && !filename.contains('/') && !filename.contains('\\') {
                let target = std::path::Path::new(uploads_dir).join(filename);
                let _ = std::fs::remove_file(target);
            }
        }
    }
}

pub async fn upload_setting_image(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(kind): Path<String>,
    mut multipart: Multipart,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["role.manage", "product.crud"])?;

    let col_name = match kind.as_str() {
        "qris" => "\"qrisImageUrl\"",
        "logo" => "\"logoUrl\"",
        _ => {
            return Err(AppError::BadRequest(
                "Tipe gambar tidak valid (harus 'qris' atau 'logo')".to_string(),
            ))
        }
    };

    let mut file_bytes: Option<Vec<u8>> = None;
    let mut ext = "png".to_string();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Gagal membaca file upload: {}", e)))?
    {
        if field.name() == Some("file") || field.file_name().is_some() {
            let content_type = field.content_type().unwrap_or("").to_lowercase();
            let orig_name = field.file_name().unwrap_or("").to_lowercase();

            ext = if content_type.contains("jpeg") || content_type.contains("jpg") || orig_name.ends_with(".jpg") || orig_name.ends_with(".jpeg") {
                "jpg".to_string()
            } else if content_type.contains("webp") || orig_name.ends_with(".webp") {
                "webp".to_string()
            } else if content_type.contains("png") || orig_name.ends_with(".png") {
                "png".to_string()
            } else {
                return Err(AppError::BadRequest(
                    "Format file harus berupa gambar PNG, JPG, atau WebP".to_string(),
                ));
            };

            let data = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Gagal membaca data gambar: {}", e)))?;

            if data.is_empty() {
                return Err(AppError::BadRequest("File gambar kosong".to_string()));
            }
            if data.len() > 4 * 1024 * 1024 {
                return Err(AppError::BadRequest(
                    "Ukuran gambar maksimal 4 MB".to_string(),
                ));
            }
            file_bytes = Some(data.to_vec());
            break;
        }
    }

    let bytes = file_bytes
        .ok_or_else(|| AppError::BadRequest("File gambar tidak ditemukan dalam request".to_string()))?;

    // Verify actual image magic bytes (PNG / JPEG / WebP) instead of trusting Content-Type/filename
    let verified_ext = detect_image_magic_ext(&bytes).ok_or_else(|| {
        AppError::BadRequest(
            "Isi file bukan gambar PNG, JPG, atau WebP yang valid".to_string(),
        )
    })?;
    let _ = ext;

    std::fs::create_dir_all(&state.uploads_dir)
        .map_err(|e| AppError::Internal(format!("Gagal membuat folder uploads: {}", e)))?;

    // Fetch existing URL so we can clean up the old file after replacement
    let select_sql = format!("SELECT {} FROM store_settings WHERE id = 1", col_name);
    let old_url: Option<String> = sqlx::query_scalar(&select_sql)
        .fetch_optional(&state.db)
        .await?
        .flatten();

    let filename = format!("{}-{}.{}", kind, uuid::Uuid::new_v4(), verified_ext);
    let full_path = std::path::Path::new(&state.uploads_dir).join(&filename);
    std::fs::write(&full_path, &bytes)
        .map_err(|e| AppError::Internal(format!("Gagal menyimpan file gambar: {}", e)))?;

    let public_url = format!("/uploads/{}", filename);

    let update_sql = format!(
        "UPDATE store_settings SET {} = $1, \"updatedAt\" = NOW() WHERE id = 1",
        col_name
    );
    sqlx::query(&update_sql)
        .bind(&public_url)
        .execute(&state.db)
        .await?;

    remove_old_upload_file(&state.uploads_dir, old_url);

    let _ = sqlx::query(
        r#"
        INSERT INTO audit_logs ("userId", action, entity, "entityId", details)
        VALUES ($1, 'UPDATE', 'StoreSettings', 1, $2)
        "#,
    )
    .bind(auth.id)
    .bind(json!({ "type": format!("upload_{}", kind), "note": public_url }).to_string())
    .execute(&state.db)
    .await;

    Ok(Json(json!({
        "url": public_url,
        "message": if kind == "qris" { "Foto QRIS berhasil diunggah" } else { "Logo aplikasi berhasil diunggah" }
    })))
}

pub async fn delete_setting_image(
    State(state): State<SharedState>,
    auth: AuthUser,
    Path(kind): Path<String>,
) -> Result<Json<Value>, AppError> {
    auth.require_permission(&["role.manage", "product.crud"])?;

    let col_name = match kind.as_str() {
        "qris" => "\"qrisImageUrl\"",
        "logo" => "\"logoUrl\"",
        _ => {
            return Err(AppError::BadRequest(
                "Tipe gambar tidak valid (harus 'qris' atau 'logo')".to_string(),
            ))
        }
    };

    let select_sql = format!("SELECT {} FROM store_settings WHERE id = 1", col_name);
    let old_url: Option<String> = sqlx::query_scalar(&select_sql)
        .fetch_optional(&state.db)
        .await?
        .flatten();

    let update_sql = format!(
        "UPDATE store_settings SET {} = NULL, \"updatedAt\" = NOW() WHERE id = 1",
        col_name
    );
    sqlx::query(&update_sql).execute(&state.db).await?;

    remove_old_upload_file(&state.uploads_dir, old_url);

    let _ = sqlx::query(
        r#"
        INSERT INTO audit_logs ("userId", action, entity, "entityId", details)
        VALUES ($1, 'DELETE', 'StoreSettings', 1, $2)
        "#,
    )
    .bind(auth.id)
    .bind(json!({ "type": format!("delete_{}", kind) }).to_string())
    .execute(&state.db)
    .await;

    Ok(Json(json!({
        "message": if kind == "qris" { "Foto QRIS berhasil dihapus" } else { "Logo aplikasi dikembalikan ke default" }
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_masking_never_leaks_full_value() {
        let key = Some("sk-proj-1234567890abcdef".to_string());
        let masked = mask_secret(&key).unwrap();
        assert_eq!(masked, "••••••••cdef");
        assert!(is_masked_placeholder(&masked));
        assert!(!is_masked_placeholder("sk-live-realkey123"));
        assert_eq!(mask_secret(&Some("   ".to_string())), None);
    }

    #[test]
    fn ssrf_guard_blocks_internal_and_non_https_cloud_urls() {
        assert!(validate_ai_base_url("openai", &Some("https://api.openai.com/v1".to_string())).is_ok());
        assert!(validate_ai_base_url("openai", &Some("http://api.openai.com/v1".to_string())).is_err());
        assert!(validate_ai_base_url("openai", &Some("https://169.254.169.254/latest".to_string())).is_err());
        assert!(validate_ai_base_url("openai", &Some("https://127.0.0.1:8080".to_string())).is_err());
        assert!(validate_ai_base_url("openai", &Some("https://192.168.1.10/v1".to_string())).is_err());
        assert!(validate_ai_base_url("openai", &Some("https://localhost:5000".to_string())).is_err());

        // Ollama only allows explicit loopback
        assert!(validate_ai_base_url("ollama", &Some("http://localhost:11434".to_string())).is_ok());
        assert!(validate_ai_base_url("ollama", &Some("http://127.0.0.1:11434".to_string())).is_ok());
        assert!(validate_ai_base_url("ollama", &Some("http://169.254.169.254/".to_string())).is_err());
        assert!(validate_ai_base_url("ollama", &Some("http://192.168.1.5:11434".to_string())).is_err());
    }

    #[test]
    fn image_magic_bytes_detects_real_formats_and_rejects_spoofed_files() {
        assert_eq!(detect_image_magic_ext(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(detect_image_magic_ext(b"\xFF\xD8\xFF\xE0jpeg"), Some("jpg"));
        assert_eq!(detect_image_magic_ext(b"RIFF\x00\x00\x00\x00WEBPdata"), Some("webp"));
        assert_eq!(detect_image_magic_ext(b"<html><script>alert(1)</script></html>"), None);
        assert_eq!(detect_image_magic_ext(b"PK\x03\x04"), None);
    }
}
