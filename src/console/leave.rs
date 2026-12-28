use crate::actions::leave_signing::reconcile_all;
use crate::config::services::Documenso;
use crate::integration::signing::DocumensoSigning;
use laravel::config::Section;
use laravel::console::{Console, command};

/// Pull the real status of every leave request waiting for signatures from Documenso and apply it
/// (done, declined, cancelled, plus the sealed PDF). The safety net when a webhook is missed, and the
/// only way to sync on a machine Documenso cannot call (localhost).
#[command("leave:reconcile")]
pub async fn reconcile(documenso: Section<Documenso>, console: &mut Console) -> laravel::Result<u8> {
    let (checked, finished, errors) = reconcile_all(&documenso, &DocumensoSigning).await?;
    console.info(format!(
        "Cuti menunggu tanda tangan: {checked} dicek, {finished} berubah status."
    ));
    for error in &errors {
        console.warn(error.clone());
    }
    Ok(if errors.is_empty() { 0 } else { 1 })
}
