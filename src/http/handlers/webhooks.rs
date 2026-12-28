//! Inbound webhooks. Documenso tells us "something changed"; we never trust the body for state, we
//! queue a reconcile that asks Documenso for the real status.

use laravel::config::Section;
use laravel::prelude::*;
use serde_json::Value;

use crate::actions::leave_signing::{ReconcileLeaveJob, leave_id_for_envelope};
use crate::config::services::Documenso;

/// Constant-time byte comparison so the secret cannot be guessed one character at a time.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// POST /api/v1/webhooks/documenso
pub async fn documenso(config: Section<Documenso>, request: Request) -> laravel::Result<&'static str> {
    // No secret configured means the endpoint is closed, not open.
    let Some(secret) = config.webhook_secret.as_deref().filter(|s| !s.is_empty()) else {
        return Err(laravel::abort(503));
    };
    let given = request.header("x-documenso-secret").unwrap_or_default();
    if !same(given.as_bytes(), secret.as_bytes()) {
        return Err(laravel::abort(401));
    }

    let body: Value = request.json()?;
    let envelope_id = body["payload"]["envelopeId"].as_str().unwrap_or_default();
    if let Some(leave_id) = leave_id_for_envelope(envelope_id).await? {
        ReconcileLeaveJob { leave_id }.dispatch().await?;
    }
    // Unknown envelopes (other apps sharing the instance) are acknowledged so Documenso stops retrying.
    Ok("ok")
}

#[cfg(test)]
mod tests {
    use super::same;

    #[test]
    fn secrets_compare_exactly() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"abcd"));
        assert!(!same(b"", b"x"));
    }
}
