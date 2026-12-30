use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct TaskMgr {
    #[env("TASKMGR_BASE_URL", default = "https://taskmanager.apps.sismedika.com")]
    pub base_url: String,
    #[env("TASKMGR_API_TOKEN")]
    pub api_token: Option<String>,
    #[env("TASKMGR_SERVICE_USER")]
    pub service_user: Option<String>,
    #[env("TASKMGR_SERVICE_PASSWORD")]
    pub service_password: Option<String>,
}

/// Documenso (digital signing). Every value is optional so a missing key never breaks boot; sending
/// reports "belum dikonfigurasi" instead.
#[derive(Debug, Clone, Section)]
pub struct Documenso {
    /// e.g. `https://sign.example.com/api/v2`
    #[env("DOCUMENSO_API_BASE")]
    pub api_base: Option<String>,
    #[env("DOCUMENSO_API_TOKEN")]
    pub api_token: Option<String>,
    #[env("DOCUMENSO_WEBHOOK_SECRET")]
    pub webhook_secret: Option<String>,
}

/// OnlyOffice Document Server (spreadsheet editor for the leave form). Unset hides the editor.
#[derive(Debug, Clone, Section)]
pub struct OnlyOffice {
    /// Where the browser and this app reach the document server, e.g. `http://localhost:8088`.
    #[env("ONLYOFFICE_URL")]
    pub url: Option<String>,
    #[env("ONLYOFFICE_JWT_SECRET")]
    pub jwt_secret: Option<String>,
    /// Where the document server reaches this app; differs from `APP_URL` when it runs in Docker.
    #[env("ONLYOFFICE_APP_URL", default = "http://localhost:8000")]
    pub app_url: String,
}

/// Reverse proxies whose `X-Forwarded-*` headers are trusted (Nginx on the same host in production).
#[derive(Debug, Clone, Section)]
pub struct TrustedProxies {
    /// Comma-separated IPs or networks; loopback by default.
    #[env("TRUSTED_PROXIES", default = "127.0.0.1/32,::1/128")]
    pub addresses: String,
}
