pub mod actions;
pub mod authenticate;
pub mod catalog;
pub mod create;
pub mod fallback;
pub mod tasks;
pub mod web_session;
pub mod worklog_card;

pub use actions::{TaskWriteOutcome, assign_task, dev_done_task, take_task};
pub use authenticate::{Outcome, TaskMgrSession, authenticate, service_token};
pub use catalog::{
    TaskMgrModule, TaskMgrProduct, TaskMgrUser, fetch_modules, fetch_products, fetch_users, finish_sync_run,
    pull_master_modules, pull_master_products, pull_master_users, start_sync_run, upsert_modules, upsert_products,
    upsert_users,
};
pub use create::{
    AssignOutcome, CreateOutcome, GeneralTaskInput, NewTask, TaskCreator, TaskMgrCreate, TaskMgrGeneralCreate,
};
pub use fallback::{store, verify};
pub use tasks::{
    TaskMgrAttachment, TaskMgrDiscussion, TaskMgrMessage, TaskMgrTask, TasksPage, fetch_task_detail,
    fetch_task_discussion, fetch_tasks, sync_product_tasks, upsert_tasks,
};
pub use web_session::{
    AssignOutcome as WebAssignOutcome, CardOutcome, DevDoneGateway, DevDoneOutcome, TakeoverGateway, TakeoverOutcome,
    TaskMgrWeb, WebLogin, WebLoginOutcome, WebSession, WorklogGateway, WorklogOutcome, WorklogSubmission,
};
pub use worklog_card::{CardRow, RowMatch, WantedRow, WorklogCard, parse_card};
