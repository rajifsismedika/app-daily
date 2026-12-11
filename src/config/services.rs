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
    pub api_token: String,
}
