pub mod cutover;
mod inspire;
pub mod leave;
pub mod master;

use crate::actions::sync::SyncAllProductsJob;
use laravel::schedule::{self, Schedule};
pub mod roles;
pub mod taskmgr;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule.job(SyncAllProductsJob).hourly();
    schedule
        .command("leave:reconcile")
        .every_fifteen_minutes()
        .without_overlapping();
    // schedule.command("users:role").every_minute(); // not a scheduled command
}
