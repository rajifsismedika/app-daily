//! Documenso REST client (`/api/v2/envelope/*`). Contract verified against the live instance, see
//! `docs/design/leave-plan.md` §9.

use laravel::http::client::{self, Attachment};
use serde::Deserialize;
use serde_json::json;

use super::{EnvelopeRequest, EnvelopeState, EnvelopeStatus, Outcome, SignerLink, SignerState, SigningProvider};
use crate::config::services::Documenso;

pub struct DocumensoSigning;

fn excerpt(body: &str) -> String {
    body.chars().take(200).collect()
}

fn credentials(config: &Documenso) -> Result<(String, String), String> {
    match (config.api_base.as_deref(), config.api_token.as_deref()) {
        (Some(base), Some(token)) if !base.is_empty() && !token.is_empty() => {
            Ok((base.trim_end_matches('/').to_string(), token.to_string()))
        }
        _ => Err("Documenso belum dikonfigurasi (DOCUMENSO_API_BASE / DOCUMENSO_API_TOKEN)".to_string()),
    }
}

/// `https://host/api/v2` -> `https://host`; signing pages live at `<origin>/sign/<token>`.
fn origin(base: &str) -> String {
    base.split_once("/api/")
        .map_or(base, |(origin, _)| origin)
        .trim_end_matches('/')
        .to_string()
}

fn request_payload(request: &EnvelopeRequest) -> serde_json::Value {
    let recipients: Vec<_> = request
        .signers
        .iter()
        .map(|signer| {
            let fields: Vec<_> = signer
                .boxes
                .iter()
                .map(|b| {
                    json!({
                        "identifier": 0,
                        "type": "SIGNATURE",
                        "page": b.page,
                        "positionX": b.x,
                        "positionY": b.y,
                        "width": b.width,
                        "height": b.height,
                    })
                })
                .collect();
            json!({
                "email": signer.email,
                "name": signer.name,
                "role": "SIGNER",
                "signingOrder": signer.order,
                "fields": fields,
            })
        })
        .collect();

    json!({
        "type": "DOCUMENT",
        "title": request.title,
        "externalId": request.external_ref,
        "recipients": recipients,
        "meta": {
            "subject": request.subject,
            "message": request.message,
            "signingOrder": "SEQUENTIAL",
            "distributionMethod": "EMAIL",
            // Covers only the invitation: Documenso still mails the signed copy at the end.
            "emailSettings": { "recipientSigningRequest": request.provider_invites },
        },
    })
}

#[derive(Deserialize)]
struct Created {
    id: String,
}

#[derive(Deserialize)]
struct Envelope {
    status: String,
    #[serde(default, rename = "completedAt")]
    completed_at: Option<String>,
    #[serde(default)]
    recipients: Vec<Recipient>,
    #[serde(default, rename = "envelopeItems")]
    items: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
}

#[derive(Deserialize)]
struct Recipient {
    id: i64,
    email: String,
    #[serde(default, rename = "signingOrder")]
    signing_order: Option<i32>,
    #[serde(default)]
    token: String,
    #[serde(default, rename = "signingStatus")]
    signing_status: String,
    #[serde(default, rename = "signedAt")]
    signed_at: Option<String>,
}

fn status_of(raw: &str) -> EnvelopeStatus {
    match raw {
        "COMPLETED" => EnvelopeStatus::Completed,
        "REJECTED" => EnvelopeStatus::Rejected,
        "CANCELLED" => EnvelopeStatus::Cancelled,
        _ => EnvelopeStatus::Pending,
    }
}

/// Map a transport/HTTP result to an outcome, or hand the response back when it is a success.
fn classify<T>(result: Result<client::Response, client::Error>, what: &str) -> Result<client::Response, Outcome<T>> {
    let response = match result {
        Ok(response) => response,
        Err(client::Error::Connection(error)) if error.is_timeout() => {
            return Err(Outcome::Unknown(format!("Documenso timeout ({what}): {error}")));
        }
        Err(error) => {
            return Err(Outcome::Unreachable(format!(
                "Documenso tidak terjangkau ({what}): {error}"
            )));
        }
    };
    if response.server_error() {
        return Err(Outcome::Unknown(format!(
            "Documenso {} ({what}) {}",
            response.status(),
            excerpt(&response.text())
        )));
    }
    if !response.successful() {
        return Err(Outcome::Rejected(format!(
            "Documenso {} ({what}) {}",
            response.status(),
            excerpt(&response.text())
        )));
    }
    Ok(response)
}

async fn get_envelope(base: &str, token: &str, envelope_id: &str) -> Result<Envelope, Outcome<()>> {
    let got = client::get(format!("{base}/envelope/{envelope_id}"))
        .header("authorization", token)
        .await;
    match classify::<()>(got, "get") {
        Ok(response) => response
            .json::<Envelope>()
            .map_err(|error| Outcome::Unknown(format!("Balasan envelope tidak terbaca: {error}"))),
        Err(outcome) => Err(outcome),
    }
}

fn recast<T>(outcome: Outcome<()>) -> Outcome<T> {
    match outcome {
        Outcome::Rejected(m) => Outcome::Rejected(m),
        Outcome::Unreachable(m) => Outcome::Unreachable(m),
        Outcome::Unknown(m) => Outcome::Unknown(m),
        Outcome::Done(()) => Outcome::Unknown("tidak ada hasil".to_string()),
    }
}

/// The envelope's PDF; `version` is `signed` or `pending`.
async fn download(config: &Documenso, envelope_id: &str, version: &str) -> Outcome<Vec<u8>> {
    let (base, token) = match credentials(config) {
        Ok(pair) => pair,
        Err(message) => return Outcome::Rejected(message),
    };
    let envelope = match get_envelope(&base, &token, envelope_id).await {
        Ok(envelope) => envelope,
        Err(outcome) => return recast(outcome),
    };
    let Some(item) = envelope.items.first() else {
        return Outcome::Rejected("Envelope tidak punya dokumen".to_string());
    };
    let got = client::get(format!("{base}/envelope/item/{}/download?version={version}", item.id))
        .header("authorization", &token)
        .await;
    match classify::<Vec<u8>>(got, "download") {
        Ok(response) if response.bytes().starts_with(b"%PDF") => Outcome::Done(response.bytes().to_vec()),
        Ok(_) => Outcome::Unknown("Documenso mengirim berkas yang bukan PDF".to_string()),
        Err(outcome) => outcome,
    }
}

impl SigningProvider for DocumensoSigning {
    async fn fetch(&self, config: &Documenso, envelope_id: &str) -> Outcome<EnvelopeState> {
        let (base, token) = match credentials(config) {
            Ok(pair) => pair,
            Err(message) => return Outcome::Rejected(message),
        };
        match get_envelope(&base, &token, envelope_id).await {
            Ok(envelope) => Outcome::Done(EnvelopeState {
                status: status_of(&envelope.status),
                completed_at: envelope.completed_at,
                signers: envelope
                    .recipients
                    .into_iter()
                    .map(|r| SignerState {
                        external_id: r.id.to_string(),
                        email: r.email,
                        signed: r.signing_status == "SIGNED",
                        rejected: r.signing_status == "REJECTED",
                        signed_at: r.signed_at,
                    })
                    .collect(),
            }),
            Err(outcome) => recast(outcome),
        }
    }

    async fn download_signed(&self, config: &Documenso, envelope_id: &str) -> Outcome<Vec<u8>> {
        download(config, envelope_id, "signed").await
    }

    async fn download_pending(&self, config: &Documenso, envelope_id: &str) -> Outcome<Vec<u8>> {
        download(config, envelope_id, "pending").await
    }

    async fn delete(&self, config: &Documenso, envelope_id: &str) -> Outcome<()> {
        let (base, token) = match credentials(config) {
            Ok(pair) => pair,
            Err(message) => return Outcome::Rejected(message),
        };
        let sent = client::post(format!("{base}/envelope/delete"))
            .header("authorization", &token)
            .json(json!({ "envelopeId": envelope_id }))
            .await;
        if matches!(&sent, Ok(response) if response.status() == 404) {
            return Outcome::Done(());
        }
        match classify::<()>(sent, "delete") {
            Ok(_) => Outcome::Done(()),
            Err(outcome) => outcome,
        }
    }

    async fn create(&self, config: &Documenso, request: &EnvelopeRequest) -> Outcome<String> {
        let (base, token) = match credentials(config) {
            Ok(pair) => pair,
            Err(message) => return Outcome::Rejected(message),
        };
        let payload = request_payload(request).to_string();

        let sent = client::post(format!("{base}/envelope/create"))
            .header("authorization", &token)
            .attach(
                "files",
                Attachment::from_data(request.pdf.clone(), "form-cuti.pdf").mime("application/pdf"),
            )
            .form([("payload", payload.as_str())])
            .await;
        let response = match classify::<String>(sent, "create") {
            Ok(response) => response,
            Err(outcome) => return outcome,
        };
        match response.json::<Created>() {
            Ok(created) => Outcome::Done(created.id),
            Err(error) => Outcome::Unknown(format!(
                "Documenso membuat envelope tetapi balasan tidak terbaca: {error}"
            )),
        }
    }

    async fn distribute(&self, config: &Documenso, envelope_id: &str) -> Outcome<Vec<SignerLink>> {
        let (base, token) = match credentials(config) {
            Ok(pair) => pair,
            Err(message) => return Outcome::Rejected(message),
        };
        let get = || async {
            let got = client::get(format!("{base}/envelope/{envelope_id}"))
                .header("authorization", &token)
                .await;
            classify::<Vec<SignerLink>>(got, "get").and_then(|response| {
                response
                    .json::<Envelope>()
                    .map_err(|error| Outcome::Unknown(format!("Balasan envelope tidak terbaca: {error}")))
            })
        };

        let envelope = match get().await {
            Ok(envelope) => envelope,
            Err(outcome) => return outcome,
        };

        // A retry after a lost reply finds the envelope already sent; only a draft needs distributing.
        let envelope = if envelope.status == "DRAFT" {
            let sent = client::post(format!("{base}/envelope/distribute"))
                .header("authorization", &token)
                .json(json!({ "envelopeId": envelope_id }))
                .await;
            if let Err(outcome) = classify::<Vec<SignerLink>>(sent, "distribute") {
                return outcome;
            }
            match get().await {
                Ok(envelope) => envelope,
                Err(outcome) => return outcome,
            }
        } else {
            envelope
        };

        let origin = origin(&base);
        Outcome::Done(
            envelope
                .recipients
                .into_iter()
                .map(|r| SignerLink {
                    email: r.email,
                    order: r.signing_order.unwrap_or_default(),
                    external_id: r.id.to_string(),
                    url: format!("{origin}/sign/{}", r.token),
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signing_pages_live_at_the_instance_origin() {
        assert_eq!(origin("https://sign.example.com/api/v2"), "https://sign.example.com");
        assert_eq!(origin("https://sign.example.com"), "https://sign.example.com");
    }
}
