use crate::actions::taskmgr::pull_master_users;
use crate::config::services::TaskMgr;
use laravel::config::Section;
use laravel::console::{Console, command};

/// Refresh the local employee mirror from TaskMgr's master user list.
///
/// Assignee names resolve from this mirror, so a task assigned to someone the mirror has not seen
/// yet renders as if nobody owns it until this runs.
#[command("taskmgr:pull-users")]
pub async fn pull_users(taskmgr: Section<TaskMgr>, console: &mut Console) -> laravel::Result<u8> {
    let (created, updated) = pull_master_users(&taskmgr).await?;

    console.info(format!(
        "Master user ditarik: {created} karyawan baru, {updated} diperbarui."
    ));

    Ok(0)
}
