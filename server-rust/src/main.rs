mod error;
mod handlers;
mod middleware;
mod models;
mod state;

use axum::{
    extract::{DefaultBodyLimit, Request},
    http::{header, HeaderValue, Method, StatusCode, Uri},
    middleware::{self as axum_middleware, Next},
    response::IntoResponse,
    routing::{delete, get, post, put},
    Router,
};
use rust_embed::RustEmbed;
use sqlx::{postgres::PgPoolOptions, Executor};
use std::{
    net::SocketAddr,
    path::{Component, Path},
    sync::Arc,
};
use tower_http::{
    compression::CompressionLayer,
    cors::{AllowHeaders, AllowOrigin, CorsLayer},
    services::ServeDir,
    trace::TraceLayer,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(RustEmbed)]
#[folder = "../client/dist"]
struct FrontendAssets;

fn is_safe_relative_path(rel_path: &str) -> bool {
    if rel_path.contains("..") || rel_path.contains('\\') {
        return false;
    }
    Path::new(rel_path)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
}

fn cache_control_for(path: &str) -> &'static str {
    if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else if path.ends_with(".html") || path.is_empty() {
        "no-cache, no-store, must-revalidate"
    } else {
        "public, max-age=3600"
    }
}

async fn static_spa_handler(uri: Uri) -> impl IntoResponse {
    let mut path = uri.path().trim_start_matches('/').to_string();
    if path.is_empty() {
        path = "index.html".to_string();
    }

    // Security guard: block path traversal attempts (e.g. /../../.env)
    if !is_safe_relative_path(&path) {
        return (StatusCode::BAD_REQUEST, "Invalid path").into_response();
    }

    // Try disk first if CLIENT_DIST_DIR, ../client/dist, or ./dist exists
    let disk_candidates = [
        std::env::var("CLIENT_DIST_DIR").unwrap_or_default(),
        "../client/dist".to_string(),
        "./dist".to_string(),
    ];

    for dir in &disk_candidates {
        if !dir.is_empty() {
            if let Ok(base_canon) = std::fs::canonicalize(dir) {
                let candidate = base_canon.join(&path);
                if let Ok(file_canon) = std::fs::canonicalize(&candidate) {
                    if file_canon.starts_with(&base_canon) && file_canon.is_file() {
                        if let Ok(data) = tokio::fs::read(&file_canon).await {
                            let mime = mime_guess::from_path(&path).first_or_octet_stream();
                            return (
                                [
                                    (header::CONTENT_TYPE, mime.as_ref()),
                                    (header::CACHE_CONTROL, cache_control_for(&path)),
                                ],
                                data,
                            )
                                .into_response();
                        }
                    }
                }
            }
        }
    }

    // Fallback to embedded in-binary assets
    match FrontendAssets::get(&path) {
        Some(content) => {
            let mime = mime_guess::from_path(&path).first_or_octet_stream();
            (
                [
                    (header::CONTENT_TYPE, mime.as_ref()),
                    (header::CACHE_CONTROL, cache_control_for(&path)),
                ],
                content.data,
            )
                .into_response()
        }
        None => {
            // Check index.html on disk
            for dir in &disk_candidates {
                if !dir.is_empty() {
                    let index_path = Path::new(dir).join("index.html");
                    if index_path.is_file() {
                        if let Ok(data) = tokio::fs::read(&index_path).await {
                            return (
                                [
                                    (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                                    (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
                                ],
                                data,
                            )
                                .into_response();
                        }
                    }
                }
            }

            // SPA fallback: return embedded index.html
            match FrontendAssets::get("index.html") {
                Some(content) => (
                    [
                        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                        (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
                    ],
                    content.data,
                )
                    .into_response(),
                None => (StatusCode::NOT_FOUND, "Frontend index.html not found").into_response(),
            }
        }
    }
}

async fn security_headers_middleware(req: Request, next: Next) -> impl IntoResponse {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("DENY"),
    );
    headers.insert(
        header::HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        header::HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("geolocation=(), microphone=(), payment=()"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self' data: blob:; script-src 'self' 'unsafe-inline' 'unsafe-eval'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src 'self' data: https://fonts.gstatic.com; img-src 'self' data: blob: https: http:; connect-src 'self' https: http: ws: wss:; frame-ancestors 'none'; base-uri 'self';",
        ),
    );
    res
}

async fn ensure_db_schema_and_indexes(pool: &sqlx::PgPool) {
    let statements = [
        // Store, branding, QRIS, payment accounts & POS rules table
        r#"CREATE TABLE IF NOT EXISTS store_settings (
            id INT PRIMARY KEY DEFAULT 1,
            "appName" TEXT NOT NULL DEFAULT 'POS System',
            "storeName" TEXT NOT NULL DEFAULT 'POS SYSTEM STORE',
            address TEXT NOT NULL DEFAULT 'Jl. Jendral Sudirman Kav. 52, Jakarta',
            phone TEXT NOT NULL DEFAULT '(021) 5299-1000',
            "footerLine1" TEXT NOT NULL DEFAULT 'Terima kasih atas kunjungan Anda!',
            "footerLine2" TEXT NOT NULL DEFAULT 'Barang yang dibeli tidak dapat ditukar',
            "paperWidth" TEXT NOT NULL DEFAULT '80mm',
            "logoUrl" TEXT,
            "qrisImageUrl" TEXT,
            "paymentAccounts" JSONB NOT NULL DEFAULT '[{"bank":"BCA","accountNumber":"8830192831","accountName":"POS Store Official"},{"bank":"Mandiri","accountNumber":"137001928312","accountName":"POS Store Official"},{"bank":"GoPay / OVO / Dana","accountNumber":"081234567890","accountName":"POS Store"}]'::jsonb,
            "requireOpenShift" BOOLEAN NOT NULL DEFAULT false,
            "taxRate" NUMERIC(5,2) NOT NULL DEFAULT 0,
            "serviceChargeRate" NUMERIC(5,2) NOT NULL DEFAULT 0,
            "updatedAt" TIMESTAMP NOT NULL DEFAULT NOW()
        )"#,
        // Seamless migration for existing store_settings tables
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "appName" TEXT NOT NULL DEFAULT 'POS System'"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "logoUrl" TEXT"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "qrisImageUrl" TEXT"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "paymentAccounts" JSONB NOT NULL DEFAULT '[{"bank":"BCA","accountNumber":"8830192831","accountName":"POS Store Official"},{"bank":"Mandiri","accountNumber":"137001928312","accountName":"POS Store Official"},{"bank":"GoPay / OVO / Dana","accountNumber":"081234567890","accountName":"POS Store"}]'::jsonb"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "requireOpenShift" BOOLEAN NOT NULL DEFAULT false"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "taxRate" NUMERIC(5,2) NOT NULL DEFAULT 0"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "serviceChargeRate" NUMERIC(5,2) NOT NULL DEFAULT 0"#,
        r#"INSERT INTO store_settings (id) VALUES (1) ON CONFLICT (id) DO NOTHING"#,
        // Performance indexes for long-term high-volume POS operations
        r#"CREATE INDEX IF NOT EXISTS idx_sales_date_status ON sales (date DESC, status)"#,
        r#"CREATE INDEX IF NOT EXISTS idx_sales_cash_session ON sales ("cashSessionId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_sales_customer ON sales ("customerId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_sales_user ON sales ("userId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_sale_details_sale ON sale_details ("saleId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_sale_details_product ON sale_details ("productId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_payments_sale ON payments ("saleId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_stock_movements_created ON stock_movements ("createdAt" DESC)"#,
        r#"CREATE INDEX IF NOT EXISTS idx_stock_movements_product ON stock_movements ("productId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_audit_logs_created ON audit_logs ("createdAt" DESC)"#,
        r#"CREATE INDEX IF NOT EXISTS idx_audit_logs_action_entity ON audit_logs (action, entity)"#,
        r#"CREATE INDEX IF NOT EXISTS idx_products_active_cat ON products ("isActive", "categoryId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_cash_sessions_status ON cash_sessions (status, "openedAt" DESC)"#,
        // Wholesale, Buy X Get Y, Category, Member & Order discount rules extension
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS scope TEXT NOT NULL DEFAULT 'ORDER'"#,
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS "productId" INT REFERENCES products(id) ON DELETE CASCADE"#,
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS "categoryId" INT REFERENCES categories(id) ON DELETE CASCADE"#,
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS "minQuantity" INT NOT NULL DEFAULT 1"#,
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS "bonusQuantity" INT NOT NULL DEFAULT 0"#,
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS "pricingMode" TEXT NOT NULL DEFAULT 'ORDER'"#,
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS "unitLabel" TEXT"#,
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS "maxDiscount" NUMERIC(12,2)"#,
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS "autoApply" BOOLEAN NOT NULL DEFAULT false"#,
        r#"ALTER TABLE discounts ADD COLUMN IF NOT EXISTS "targetTier" TEXT"#,
        r#"CREATE INDEX IF NOT EXISTS idx_discounts_scope_product ON discounts (scope, "productId", "isActive")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_discounts_scope_category ON discounts (scope, "categoryId", "isActive")"#,
        r#"ALTER TABLE sale_details ADD COLUMN IF NOT EXISTS "pricingMode" TEXT"#,
        r#"CREATE TABLE IF NOT EXISTS barcode_cache (
            barcode TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            brand TEXT,
            category TEXT,
            image TEXT,
            "suggestedPrice" NUMERIC(12,2),
            source TEXT,
            "updatedAt" TIMESTAMP NOT NULL DEFAULT NOW()
        )"#,
        // v2.3.0: AI Assistant & Telegram/WA Owner Alert settings
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "aiProvider" TEXT NOT NULL DEFAULT 'local'"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "aiApiKey" TEXT"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "aiModel" TEXT NOT NULL DEFAULT 'gemini-2.5-flash'"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "aiBaseUrl" TEXT"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "telegramBotToken" TEXT"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "telegramChatId" TEXT"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "telegramNotifyShiftClose" BOOLEAN NOT NULL DEFAULT false"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "telegramNotifyAnomaly" BOOLEAN NOT NULL DEFAULT false"#,
        r#"ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS "ownerWhatsapp" TEXT"#,
        // v2.3.0: Kasbon / Piutang Pelanggan
        r#"DO $$ BEGIN
            IF NOT EXISTS (
                SELECT 1 FROM pg_enum e
                JOIN pg_type t ON e.enumtypid = t.oid
                WHERE t.typname = 'PaymentMethod' AND e.enumlabel = 'KASBON'
            ) THEN
                ALTER TYPE "PaymentMethod" ADD VALUE 'KASBON';
            END IF;
        END $$"#,
        r#"ALTER TABLE customers ADD COLUMN IF NOT EXISTS "creditLimit" NUMERIC(12,2) NOT NULL DEFAULT 0"#,
        r#"CREATE TABLE IF NOT EXISTS customer_debts (
            id SERIAL PRIMARY KEY,
            "customerId" INT NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
            "saleId" INT REFERENCES sales(id) ON DELETE SET NULL,
            "totalAmount" NUMERIC(12,2) NOT NULL,
            "paidAmount" NUMERIC(12,2) NOT NULL DEFAULT 0,
            "remainingAmount" NUMERIC(12,2) NOT NULL,
            status TEXT NOT NULL DEFAULT 'UNPAID',
            "dueDate" DATE,
            notes TEXT,
            "createdAt" TIMESTAMP NOT NULL DEFAULT NOW(),
            "updatedAt" TIMESTAMP NOT NULL DEFAULT NOW()
        )"#,
        r#"CREATE TABLE IF NOT EXISTS debt_payments (
            id SERIAL PRIMARY KEY,
            "debtId" INT NOT NULL REFERENCES customer_debts(id) ON DELETE CASCADE,
            "userId" INT REFERENCES users(id) ON DELETE SET NULL,
            amount NUMERIC(12,2) NOT NULL,
            method TEXT NOT NULL DEFAULT 'CASH',
            notes TEXT,
            "paidAt" TIMESTAMP NOT NULL DEFAULT NOW()
        )"#,
        r#"CREATE INDEX IF NOT EXISTS idx_customer_debts_customer_status ON customer_debts ("customerId", status)"#,
        // v2.3.0: Suppliers & Purchase Orders (PO)
        r#"CREATE TABLE IF NOT EXISTS suppliers (
            id SERIAL PRIMARY KEY,
            name TEXT NOT NULL,
            phone TEXT,
            email TEXT,
            address TEXT,
            notes TEXT,
            "isActive" BOOLEAN NOT NULL DEFAULT true,
            "createdAt" TIMESTAMP NOT NULL DEFAULT NOW(),
            "updatedAt" TIMESTAMP NOT NULL DEFAULT NOW()
        )"#,
        r#"CREATE TABLE IF NOT EXISTS purchase_orders (
            id SERIAL PRIMARY KEY,
            "poNumber" TEXT NOT NULL UNIQUE,
            "supplierId" INT NOT NULL REFERENCES suppliers(id) ON DELETE RESTRICT,
            "userId" INT REFERENCES users(id) ON DELETE SET NULL,
            status TEXT NOT NULL DEFAULT 'ORDERED',
            "totalAmount" NUMERIC(12,2) NOT NULL DEFAULT 0,
            notes TEXT,
            "receivedAt" TIMESTAMP,
            "createdAt" TIMESTAMP NOT NULL DEFAULT NOW()
        )"#,
        r#"CREATE TABLE IF NOT EXISTS purchase_order_items (
            id SERIAL PRIMARY KEY,
            "purchaseOrderId" INT NOT NULL REFERENCES purchase_orders(id) ON DELETE CASCADE,
            "productId" INT NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
            quantity INT NOT NULL,
            "unitCost" NUMERIC(12,2) NOT NULL,
            subtotal NUMERIC(12,2) NOT NULL,
            "expiryDate" DATE,
            "batchNumber" TEXT
        )"#,
        r#"CREATE INDEX IF NOT EXISTS idx_po_supplier_status ON purchase_orders ("supplierId", status, "createdAt" DESC)"#,
        // v2.3.0: Operational Expenses (OpEx) for Net Profit (P&L)
        r#"CREATE TABLE IF NOT EXISTS expenses (
            id SERIAL PRIMARY KEY,
            category TEXT NOT NULL DEFAULT 'LAINNYA',
            description TEXT NOT NULL,
            amount NUMERIC(12,2) NOT NULL,
            "expenseDate" DATE NOT NULL DEFAULT CURRENT_DATE,
            "paymentMethod" TEXT NOT NULL DEFAULT 'CASH',
            "userId" INT REFERENCES users(id) ON DELETE SET NULL,
            notes TEXT,
            "createdAt" TIMESTAMP NOT NULL DEFAULT NOW()
        )"#,
        r#"CREATE INDEX IF NOT EXISTS idx_expenses_date ON expenses ("expenseDate" DESC)"#,
        // v2.3.0: Product Batches & Near-Expiry (FEFO)
        r#"CREATE TABLE IF NOT EXISTS product_batches (
            id SERIAL PRIMARY KEY,
            "productId" INT NOT NULL REFERENCES products(id) ON DELETE CASCADE,
            "batchNumber" TEXT,
            quantity INT NOT NULL,
            "remainingQuantity" INT NOT NULL,
            "expiryDate" DATE NOT NULL,
            "costPrice" NUMERIC(12,2),
            "supplierId" INT REFERENCES suppliers(id) ON DELETE SET NULL,
            notes TEXT,
            "createdAt" TIMESTAMP NOT NULL DEFAULT NOW()
        )"#,
        r#"CREATE INDEX IF NOT EXISTS idx_product_batches_expiry ON product_batches ("expiryDate" ASC, "remainingQuantity")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_product_batches_product ON product_batches ("productId", "expiryDate" ASC)"#,
        // Security & Integrity Audit Remediation (v2.3.1)
        r#"ALTER TABLE customers ADD COLUMN IF NOT EXISTS "isActive" BOOLEAN NOT NULL DEFAULT true"#,
        r#"ALTER TABLE sale_details ADD COLUMN IF NOT EXISTS "costPrice" NUMERIC(12,2)"#,
        r#"ALTER TABLE sales ADD COLUMN IF NOT EXISTS "idempotencyKey" TEXT"#,
        r#"CREATE UNIQUE INDEX IF NOT EXISTS idx_sales_idempotency_key ON sales ("idempotencyKey") WHERE "idempotencyKey" IS NOT NULL"#,
        r#"CREATE INDEX IF NOT EXISTS idx_debt_payments_debt ON debt_payments ("debtId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_po_items_po ON purchase_order_items ("purchaseOrderId")"#,
        r#"CREATE INDEX IF NOT EXISTS idx_products_barcode ON products (barcode) WHERE barcode IS NOT NULL"#,
        r#"CREATE INDEX IF NOT EXISTS idx_customers_active ON customers ("isActive", name)"#,
        r#"CREATE INDEX IF NOT EXISTS idx_customers_phone ON customers (phone) WHERE phone IS NOT NULL"#,
        // Prevent accidental CASCADE wipe of customer debt ledger on customer deletion
        r#"DO $$
        DECLARE
            fk_name TEXT;
        BEGIN
            SELECT conname INTO fk_name
            FROM pg_constraint
            WHERE conrelid = 'customer_debts'::regclass
              AND confrelid = 'customers'::regclass
              AND contype = 'f'
              AND confdeltype = 'c'
            LIMIT 1;
            IF fk_name IS NOT NULL THEN
                EXECUTE format('ALTER TABLE customer_debts DROP CONSTRAINT %I', fk_name);
                ALTER TABLE customer_debts
                    ADD CONSTRAINT customer_debts_customer_id_fkey
                    FOREIGN KEY ("customerId") REFERENCES customers(id) ON DELETE RESTRICT;
            END IF;
        END $$"#,
    ];

    for sql in statements {
        if let Err(e) = sqlx::query(sql).execute(pool).await {
            tracing::warn!("Startup DB index/table init warning: {} (SQL: {})", e, sql);
        }
    }
    tracing::info!("Database store_settings & performance indexes verified.");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("Shutdown signal received, draining active requests gracefully...");
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load .env
    dotenvy::dotenv().ok();

    // Ensure logs directory exists and setup persistent daily rolling file logger + stdout
    std::fs::create_dir_all("./logs").ok();
    let file_appender = tracing_appender::rolling::daily("./logs", "pos-server.log");
    let (non_blocking_file, _log_guard) = tracing_appender::non_blocking(file_appender);

    // Initialize tracing logger (stdout + daily file)
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,server_rust=debug,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(non_blocking_file),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .expect("FATAL: DATABASE_URL tidak ditemukan di .env atau environment variables!");
    let jwt_secret = std::env::var("JWT_SECRET")
        .expect("FATAL: JWT_SECRET tidak ditemukan di .env atau environment variables!");
    let uploads_dir = std::env::var("UPLOADS_DIR").unwrap_or_else(|_| "./uploads".to_string());
    let port: u16 = std::env::var("PORT")
        .unwrap_or_else(|_| "5000".to_string())
        .parse()
        .unwrap_or(5000);

    let pg_tz_sql = if let Ok(tz) = std::env::var("APP_TIMEZONE") {
        let trimmed = tz.trim();
        if !trimmed.is_empty()
            && trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '+' | '-' | ':'))
        {
            format!("SET TIME ZONE '{}'", trimmed)
        } else {
            let offset_secs = chrono::Local::now().offset().local_minus_utc();
            let sign = if offset_secs >= 0 { '+' } else { '-' };
            let abs_secs = offset_secs.abs();
            format!(
                "SET TIME ZONE INTERVAL '{}{:02}:{:02}' HOUR TO MINUTE",
                sign,
                abs_secs / 3600,
                (abs_secs % 3600) / 60
            )
        }
    } else {
        let offset_secs = chrono::Local::now().offset().local_minus_utc();
        let sign = if offset_secs >= 0 { '+' } else { '-' };
        let abs_secs = offset_secs.abs();
        format!(
            "SET TIME ZONE INTERVAL '{}{:02}:{:02}' HOUR TO MINUTE",
            sign,
            abs_secs / 3600,
            (abs_secs % 3600) / 60
        )
    };
    let pg_tz_sql_clone = pg_tz_sql.clone();

    tracing::info!("Connecting to PostgreSQL database ({})...", pg_tz_sql);
    let pool = PgPoolOptions::new()
        .max_connections(20)
        .min_connections(2)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .idle_timeout(std::time::Duration::from_secs(300))
        .after_connect(move |conn, _meta| {
            let tz_sql = pg_tz_sql_clone.clone();
            Box::pin(async move {
                conn.execute(tz_sql.as_str()).await?;
                Ok(())
            })
        })
        .connect(&database_url)
        .await?;
    tracing::info!("Connected to PostgreSQL database successfully.");

    ensure_db_schema_and_indexes(&pool).await;

    let http_client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .pool_max_idle_per_host(10)
        .build()?;

    let shared_state = Arc::new(state::AppState {
        db: pool,
        jwt_secret,
        uploads_dir: uploads_dir.clone(),
        failed_logins: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
        http_client,
    });

    // Ensure uploads directory exists
    std::fs::create_dir_all(&uploads_dir).ok();

    // CORS configuration: allowlist explicit ALLOWED_ORIGINS + localhost/Capacitor/LAN POS origins
    let configured_origins: Vec<String> = std::env::var("ALLOWED_ORIGINS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().trim_end_matches('/').to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _parts| {
            let Ok(origin_str) = origin.to_str() else {
                return false;
            };
            let norm = origin_str.trim().trim_end_matches('/').to_lowercase();
            if configured_origins.iter().any(|o| o == "*" || o == &norm) {
                return true;
            }
            if norm == "capacitor://localhost"
                || norm == "ionic://localhost"
                || norm == "https://localhost"
                || norm == "http://localhost"
                || norm.starts_with("http://localhost:")
                || norm.starts_with("https://localhost:")
                || norm.starts_with("http://127.0.0.1:")
                || norm == "http://127.0.0.1"
            {
                return true;
            }
            // Allow local LAN POS terminals (RFC1918 private networks)
            if let Ok(parsed) = reqwest::Url::parse(&norm) {
                if let Some(host) = parsed.host_str() {
                    if let Ok(std::net::IpAddr::V4(v4)) = host.parse::<std::net::IpAddr>() {
                        if v4.is_private() || v4.is_loopback() {
                            return true;
                        }
                    }
                    if host.ends_with(".ngrok-free.dev") || host.ends_with(".ngrok-free.app") {
                        return configured_origins.is_empty()
                            || configured_origins.iter().any(|o| o.contains(host));
                    }
                }
            }
            false
        }))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
            Method::PATCH,
            Method::HEAD,
        ])
        .allow_headers(AllowHeaders::mirror_request())
        .allow_credentials(true);

    // 1. Auth routes
    let auth_routes = Router::new()
        .route("/register", post(handlers::auth::register))
        .route("/login", post(handlers::auth::login))
        .route("/profile", get(handlers::auth::profile));

    // 2. Product routes
    let product_routes = Router::new()
        .route("/", get(handlers::product::get_products))
        .route("/", post(handlers::product::create_product))
        .route(
            "/barcode-lookup/:barcode",
            get(handlers::product::lookup_barcode),
        )
        .route("/:id", get(handlers::product::get_product))
        .route("/:id", put(handlers::product::update_product))
        .route("/:id", delete(handlers::product::delete_product))
        .route("/:productId/variants", get(handlers::product::get_variants))
        .route("/:productId/variants", post(handlers::product::create_variant))
        .route(
            "/:productId/variants/:variantId",
            put(handlers::product::update_variant),
        )
        .route(
            "/:productId/variants/:variantId",
            delete(handlers::product::delete_variant),
        );

    // 3. Category routes
    let category_routes = Router::new()
        .route("/", get(handlers::category::get_categories))
        .route("/", post(handlers::category::create_category))
        .route("/:id", get(handlers::category::get_category))
        .route("/:id", put(handlers::category::update_category))
        .route("/:id", delete(handlers::category::delete_category));

    // 4. Customer routes
    let customer_routes = Router::new()
        .route("/", get(handlers::customer::get_customers))
        .route("/", post(handlers::customer::create_customer))
        .route("/:id", get(handlers::customer::get_customer))
        .route("/:id", put(handlers::customer::update_customer))
        .route("/:id", delete(handlers::customer::delete_customer));

    // 5. Sale routes
    let sale_routes = Router::new()
        .route("/", get(handlers::sale::get_sales))
        .route("/", post(handlers::sale::create_sale))
        .route("/:id", get(handlers::sale::get_sale))
        .route("/:id/void", post(handlers::sale::void_sale))
        .route("/:id/refund", post(handlers::sale::refund_sale));

    // 6. Discount routes
    let discount_routes = Router::new()
        .route("/", get(handlers::discount::get_discounts))
        .route("/", post(handlers::discount::create_discount))
        .route("/:id", put(handlers::discount::update_discount))
        .route("/:id", delete(handlers::discount::delete_discount))
        .route("/validate", post(handlers::discount::validate_promo_code));

    // 7. Voucher routes
    let voucher_routes = Router::new()
        .route("/", get(handlers::voucher::get_vouchers))
        .route("/", post(handlers::voucher::create_voucher))
        .route("/:id", delete(handlers::voucher::delete_voucher))
        .route("/validate/:code", get(handlers::voucher::validate_voucher))
        .route("/:id/use", post(handlers::voucher::use_voucher));

    // 8. Cash Session routes
    let cash_routes = Router::new()
        .route("/", get(handlers::cash::get_sessions))
        .route("/active", get(handlers::cash::get_active_session))
        .route("/open", post(handlers::cash::open_session))
        .route("/:id/close", post(handlers::cash::close_session))
        .route("/:id/movement", post(handlers::cash::add_movement))
        .route("/:id/summary", get(handlers::ai::get_shift_summary_report));

    // 9. Report routes
    let report_routes = Router::new()
        .route("/dashboard", get(handlers::report::get_dashboard_stats))
        .route("/daily", get(handlers::report::get_daily_sales))
        .route("/sales", get(handlers::report::get_sales_report))
        .route("/top-products", get(handlers::report::get_top_products))
        .route("/peak-hours", get(handlers::report::get_peak_hours))
        .route("/pnl", get(handlers::expense::get_pnl_report));

    // 10. Stock & Expiry Batch routes
    let stock_routes = Router::new()
        .route("/", get(handlers::stock::get_stock_movements))
        .route("/low-stock", get(handlers::stock::get_low_stock_products))
        .route("/", post(handlers::stock::create_stock_movement))
        .route("/batches", get(handlers::stock::get_product_batches))
        .route("/batches", post(handlers::stock::create_product_batch))
        .route("/batches/:id", delete(handlers::stock::delete_product_batch));

    // 11. Audit routes
    let audit_routes = Router::new().route("/", get(handlers::audit::get_audit_logs));

    // 12. User routes
    let user_routes = Router::new()
        .route("/", get(handlers::user::get_users))
        .route("/:id", get(handlers::user::get_user))
        .route("/", post(handlers::user::create_user))
        .route("/:id", put(handlers::user::update_user))
        .route("/:id", delete(handlers::user::delete_user))
        .route(
            "/:id/reset-password",
            post(handlers::user::reset_password),
        );

    // 13. Store Settings routes
    let settings_routes = Router::new()
        .route("/public", get(handlers::settings::get_public_settings))
        .route("/store", get(handlers::settings::get_store_settings))
        .route("/store", put(handlers::settings::update_store_settings))
        .route(
            "/upload/:kind",
            post(handlers::settings::upload_setting_image),
        )
        .route(
            "/upload/:kind",
            delete(handlers::settings::delete_setting_image),
        );

    // 14. Supplier & Purchase Order routes
    let supplier_routes = Router::new()
        .route("/", get(handlers::supplier::get_suppliers))
        .route("/", post(handlers::supplier::create_supplier))
        .route("/:id", put(handlers::supplier::update_supplier))
        .route("/:id", delete(handlers::supplier::delete_supplier))
        .route("/purchase-orders", get(handlers::supplier::get_purchase_orders))
        .route("/purchase-orders", post(handlers::supplier::create_purchase_order))
        .route("/purchase-orders/:id/receive", post(handlers::supplier::receive_purchase_order))
        .route("/purchase-orders/:id/cancel", post(handlers::supplier::cancel_purchase_order));

    // 15. Kasbon / Customer Debts routes
    let debt_routes = Router::new()
        .route("/", get(handlers::debt::get_debts))
        .route("/", post(handlers::debt::create_debt))
        .route("/:id/pay", post(handlers::debt::pay_debt))
        .route("/customer/:customerId/limit", put(handlers::debt::update_customer_credit_limit));

    // 16. Expenses / OpEx routes
    let expense_routes = Router::new()
        .route("/", get(handlers::expense::get_expenses))
        .route("/", post(handlers::expense::create_expense))
        .route("/:id", delete(handlers::expense::delete_expense));

    // 17. AI Assistant, Market Basket, Anomaly & Telegram routes
    let ai_routes = Router::new()
        .route("/chat", post(handlers::ai::ai_chat))
        .route("/insights", get(handlers::ai::get_ai_insights))
        .route("/cart-suggestions", post(handlers::ai::get_cart_suggestions))
        .route("/anomalies", get(handlers::ai::get_anomalies))
        .route("/telegram/test", post(handlers::ai::test_telegram_notification));

    let app_version = env!("CARGO_PKG_VERSION");

    // Combine all API routers
    let api_routes = Router::new()
        .route(
            "/health",
            get(
                move |axum::extract::State(st): axum::extract::State<state::SharedState>| async move {
                    match sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&st.db).await {
                        Ok(_) => (
                            StatusCode::OK,
                            axum::Json(serde_json::json!({
                                "status": "ok",
                                "database": "connected",
                                "app": "POS System Pro Max",
                                "version": app_version
                            })),
                        ),
                        Err(e) => {
                            tracing::error!("Healthcheck DB failure: {:?}", e);
                            (
                                StatusCode::SERVICE_UNAVAILABLE,
                                axum::Json(serde_json::json!({
                                    "status": "degraded",
                                    "database": "disconnected",
                                    "app": "POS System Pro Max",
                                    "version": app_version
                                })),
                            )
                        }
                    }
                },
            ),
        )
        .route("/app/version", get(move || async move {
            let download_url = format!(
                "https://github.com/Dzakiudin/Web-Based-POS-System/releases/download/v{}/toko-aznun-v{}.apk",
                app_version, app_version
            );
            axum::Json(serde_json::json!({
                "version": app_version,
                "releaseDate": "2026-11-30",
                "releaseNotes": "• AI Asisten Owner & Analitik Cerdas: tanya data omzet, laba bersih, stok, kasbon, dan jam ramai langsung pakai Bahasa Indonesia (Local Smart Engine offline + dukungan Gemini/OpenAI/Ollama).\n• Rekomendasi Bundling & Cross-Sell (Market Basket Analysis): saran upsell otomatis di Kasir, pasangan bundling, prediksi hari habis stok, dan deteksi produk slow-moving.\n• Supplier & Purchase Order (PO) + Kasbon/Piutang Pelanggan: terima PO otomatis tambah stok & hitung HPP rata-rata, checkout metode Kasbon dengan limit kredit, cicilan, dan tagih via WhatsApp.\n• Laporan Laba Rugi (P&L) & Pengeluaran Operasional (OpEx) + Pelacakan Batch Kedaluwarsa (FEFO) dengan peringatan 30 hari.\n• Printer Thermal Bluetooth ESC/POS Native Android (58mm/80mm) & Notifikasi Tutup Shift Otomatis + Deteksi Anomali Kasir ke Telegram/WhatsApp Owner.",
                "downloadUrl": download_url
            }))
        }))
        .nest("/auth", auth_routes)
        .nest("/products", product_routes)
        .nest("/categories", category_routes)
        .nest("/customers", customer_routes)
        .nest("/sales", sale_routes)
        .nest("/discounts", discount_routes)
        .nest("/vouchers", voucher_routes)
        .nest("/cash-sessions", cash_routes)
        .nest("/reports", report_routes)
        .nest("/stock-movements", stock_routes)
        .nest("/audit-logs", audit_routes)
        .nest("/users", user_routes)
        .nest("/settings", settings_routes)
        .nest("/suppliers", supplier_routes)
        .nest("/debts", debt_routes)
        .nest("/expenses", expense_routes)
        .nest("/ai", ai_routes);

    // Root app with embedded assets, security headers, 5MB body limit & gzip/brotli compression
    let app = Router::new()
        .nest("/api", api_routes)
        .nest_service("/uploads", ServeDir::new(&uploads_dir))
        .fallback(static_spa_handler)
        .layer(DefaultBodyLimit::max(5 * 1024 * 1024))
        .layer(axum_middleware::from_fn(security_headers_middleware))
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(shared_state);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let url = format!("http://localhost:{}", port);
    tracing::info!("🚀 POS Pro Max Server v{} (Rust) running on {}", app_version, url);
    println!("\n=======================================================");
    println!("  ⚡ POS System Pro Max v{} (Native Release)", app_version);
    println!("  Aplikasi kasir & ritel siap digunakan.");
    println!("  Akses sistem di browser: {}", url);
    println!("=======================================================\n");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}
