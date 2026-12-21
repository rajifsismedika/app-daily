pub mod cutover;
mod inspire;
pub mod master;

use crate::actions::sync::SyncAllProductsJob;
use laravel::schedule::{self, Schedule};
pub mod roles;
pub mod taskmgr;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule.job(SyncAllProductsJob).hourly();
    // schedule.command("users:role").every_minute(); // not a scheduled command
}
