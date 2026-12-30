//! Digital signing behind a trait: the leave feature talks to `SigningProvider`, only `documenso.rs`
//! knows Documenso. Swapping the provider touches this folder only.

use std::future::Future;

use crate::config::services::Documenso;

pub mod documenso;

pub use documenso::DocumensoSigning;

/// A signature box, in percent of the page (origin top-left).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignatureBox {
    pub page: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
pub struct Signer {
    pub name: String,
    pub email: String,
    /// 1 signs first; later signers are invited when their turn comes.
    pub order: i32,
    pub boxes: Vec<SignatureBox>,
}

#[derive(Debug, Clone)]
pub struct EnvelopeRequest {
    /// Our id for the envelope (`leave-<id>`); lets a human match it in the provider.
    pub external_ref: String,
    pub title: String,
    pub subject: String,
    pub message: String,
    pub pdf: Vec<u8>,
    pub signers: Vec<Signer>,
    /// Whether the provider mails each signer when their turn comes; otherwise the caller does.
    pub provider_invites: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignerLink {
    pub email: String,
    /// Position in the signing order; the key to match on, because two signers may share an email.
    pub order: i32,
    pub external_id: String,
    pub url: String,
}

/// What a provider call tells us. `Unknown` is the dangerous one: the envelope may already exist.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome<T> {
    Done(T),
    /// The provider refused the request; retrying the same input will not help.
    Rejected(String),
    /// The call never reached the provider; safe to retry.
    Unreachable(String),
    /// Timeout or 5xx after the request left us.
    Unknown(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeStatus {
    /// Sent, still waiting for signatures (or for the provider to seal the document).
    Pending,
    Completed,
    Rejected,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignerState {
    pub external_id: String,
    pub email: String,
    pub signed: bool,
    pub rejected: bool,
    /// RFC 3339, as the provider reports it.
    pub signed_at: Option<String>,
}

/// The provider's current view of an envelope. Always fetched, never trusted from a webhook body.
#[derive(Debug, Clone, PartialEq)]
pub struct EnvelopeState {
    pub status: EnvelopeStatus,
    pub completed_at: Option<String>,
    pub signers: Vec<SignerState>,
}

pub trait SigningProvider {
    /// Current status of the envelope and of each signer.
    fn fetch(&self, config: &Documenso, envelope_id: &str) -> impl Future<Output = Outcome<EnvelopeState>> + Send;

    /// The sealed PDF with every signature embedded. Only valid once the envelope is `Completed`.
    fn download_signed(&self, config: &Documenso, envelope_id: &str) -> impl Future<Output = Outcome<Vec<u8>>> + Send;

    /// The PDF with the signatures collected so far. Only valid while the envelope is `Pending`.
    fn download_pending(&self, config: &Documenso, envelope_id: &str)
    -> impl Future<Output = Outcome<Vec<u8>>> + Send;

    /// Delete the envelope so nobody can sign it any more. One that is already gone counts as done.
    fn delete(&self, config: &Documenso, envelope_id: &str) -> impl Future<Output = Outcome<()>> + Send;

    /// Create the envelope (document + signers + signature boxes). Returns the provider's envelope id.
    fn create(&self, config: &Documenso, request: &EnvelopeRequest) -> impl Future<Output = Outcome<String>> + Send;

    /// Send it for signing (idempotent) and return each signer's personal link.
    fn distribute(
        &self,
        config: &Documenso,
        envelope_id: &str,
    ) -> impl Future<Output = Outcome<Vec<SignerLink>>> + Send;
}
