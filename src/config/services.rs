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

/// Reverse proxies whose `X-Forwarded-*` headers are trusted (Nginx on the same host in production).
#[derive(Debug, Clone, Section)]
pub struct TrustedProxies {
    /// Comma-separated IPs or networks; loopback by default.
    #[env("TRUSTED_PROXIES", default = "127.0.0.1/32,::1/128")]
    pub addresses: String,
}
