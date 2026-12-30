//! OnlyOffice Document Server: HS256 tokens, the "save now" command and fetching the edited file.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use hmac::{Hmac, KeyInit, Mac};
use laravel::http::client;
use laravel::{Error, Result};
use serde_json::{Value, json};
use sha2::Sha256;

use crate::config::services::OnlyOffice;

/// `(server url, jwt secret)`, or `None` when the editor is not configured.
pub fn credentials(config: &OnlyOffice) -> Option<(&str, &str)> {
    let url = config.url.as_deref()?.trim_end_matches('/');
    let secret = config.jwt_secret.as_deref()?;
    (!url.is_empty() && !secret.is_empty()).then_some((url, secret))
}

fn mac(secret: &str, data: &str) -> Result<Hmac<Sha256>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|e| Error::msg(e.to_string()))?;
    mac.update(data.as_bytes());
    Ok(mac)
}

pub fn sign(secret: &str, claims: &Value) -> Result<String> {
    let data = format!(
        "{}.{}",
        B64.encode(r#"{"alg":"HS256","typ":"JWT"}"#),
        B64.encode(claims.to_string())
    );
    let signature = B64.encode(mac(secret, &data)?.finalize().into_bytes());
    Ok(format!("{data}.{signature}"))
}

/// The claims, only when the signature matches and the token has not expired.
pub fn verify(secret: &str, token: &str) -> Option<Value> {
    let (data, signature) = token.rsplit_once('.')?;
    mac(secret, data)
        .ok()?
        .verify_slice(&B64.decode(signature).ok()?)
        .ok()?;
    let claims: Value = serde_json::from_slice(&B64.decode(data.split_once('.')?.1).ok()?).ok()?;
    let expired = claims["exp"]
        .as_i64()
        .is_some_and(|exp| exp < chrono::Utc::now().timestamp());
    (!expired).then_some(claims)
}

/// Ask the server to hand the open document to our callback now. `false` when there is nothing to hand
/// over (no editor open, or no change since the last save), so the stored file is already current.
pub async fn force_save(config: &OnlyOffice, key: &str) -> Result<bool> {
    let (url, secret) = credentials(config).ok_or_else(|| Error::msg("OnlyOffice belum dikonfigurasi"))?;
    let mut body = json!({ "c": "forcesave", "key": key });
    body["token"] = json!(sign(secret, &body)?);
    let response = client::post(format!("{url}/command?shardkey={key}"))
        .json(body)
        .await
        .map_err(|e| Error::msg(format!("OnlyOffice tidak terjangkau: {e}")))?;
    let reply: Value = response
        .json()
        .map_err(|e| Error::msg(format!("Balasan OnlyOffice tidak terbaca: {e}")))?;
    match reply["error"].as_i64() {
        Some(0) => Ok(true),
        Some(1 | 4) => Ok(false),
        other => Err(Error::msg(format!("OnlyOffice menolak simpan (kode {other:?})"))),
    }
}

/// Fetch the edited file. Only the path of `file_url` is used: the host is always our configured server.
pub async fn download(config: &OnlyOffice, file_url: &str) -> Result<Vec<u8>> {
    let (url, _) = credentials(config).ok_or_else(|| Error::msg("OnlyOffice belum dikonfigurasi"))?;
    let path = file_url
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|at| &rest[at..]))
        .ok_or_else(|| Error::msg("Alamat file OnlyOffice tidak valid"))?;
    let response = client::get(format!("{url}{path}"))
        .await
        .map_err(|e| Error::msg(format!("File OnlyOffice tidak terambil: {e}")))?;
    if !response.successful() || !response.bytes().starts_with(b"PK") {
        return Err(Error::msg("File dari OnlyOffice bukan xlsx"));
    }
    Ok(response.bytes().to_vec())
}
