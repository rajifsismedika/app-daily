use crate::actions::cutover::checklist;
use laravel::console::{Console, command};

/// Print the Day-1 cutover checklist. Exits `1` while any item is still `[BELUM]`, so the command
/// can gate a handover check.
#[command("kpi:cutover")]
pub async fn cutover(console: &mut Console) -> laravel::Result<u8> {
    let items = checklist().await?;
    let mut missing = 0;

    for item in &items {
        if item.ok {
            console.line(format!("[OK] {} - {}: {}", item.key, item.label, item.detail));
        } else {
            missing += 1;
            console.line(format!("[BELUM] {} - {}: {}", item.key, item.label, item.detail));
        }
    }

    if missing == 0 {
        console.success(format!("Cutover siap: {} item lulus.", items.len()));
        Ok(0)
    } else {
        console.warn(format!(
            "{missing} dari {} item belum siap. Lihat docs/design/day1-cutover-guide.md.",
            items.len()
        ));
        Ok(1)
    }
}
