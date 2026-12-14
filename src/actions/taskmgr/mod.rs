//! TaskMgr's HTTP client, DTOs, and mirroring live in `crate::integration::taskmgr`.
//! Actions and handlers keep importing from here so the system boundary has one owner.

pub use crate::integration::taskmgr::{
    Outcome, TaskMgrSession, TaskMgrTask, TaskMgrUser, authenticate, fetch_products, fetch_tasks, fetch_users,
    finish_sync_run, pull_master_products, pull_master_users, start_sync_run, store as store_fallback,
    sync_product_tasks, upsert_products, upsert_tasks, upsert_users,
};
