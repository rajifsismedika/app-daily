use laravel::crypt;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
pub struct AiConfig {
    pub id: i64,
    pub user_id: u64,
    pub base_url: String,
    #[serde(skip)]
    pub api_key_encrypted: String,
    pub model: String,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(AiConfig)]
pub struct AiConfigFactory;

impl AiConfigFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AiConfig> {
        create!(AiConfig {
            user_id: fake.number(1..=100),
            base_url: "https://api.openai.com/v1".to_string(),
            api_key_encrypted: crypt::encrypt_string("sk-test-key").unwrap_or_default(),
            model: "gpt-4o".to_string(),
            is_active: true,
        })
    }
}

impl AiConfig {
    /// Get the decrypted API key.
    pub fn api_key(&self) -> Result<String, laravel::Error> {
        crypt::decrypt_string(&self.api_key_encrypted)
    }

    /// Set the API key (encrypts before storing).
    pub fn set_api_key(&mut self, plaintext: &str) -> Result<(), laravel::Error> {
        self.api_key_encrypted = crypt::encrypt_string(plaintext)?;
        Ok(())
    }

    /// Return a masked version of the API key for display (shows first 4 and last 4 chars).
    pub fn masked_api_key(&self) -> Result<String, laravel::Error> {
        let key = self.api_key()?;
        if key.len() <= 8 {
            return Ok("••••••••".to_string());
        }
        let prefix = &key[..4];
        let suffix = &key[key.len() - 4..];
        Ok(format!(
            "{}{}••••{}",
            prefix,
            "•".repeat(key.len().saturating_sub(8)),
            suffix
        ))
    }
}
