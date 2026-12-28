use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Deserialize;

pub const PEMOHON: &str = "pemohon";
pub const PENGGANTI: &str = "pengganti";
pub const ATASAN: &str = "atasan";

pub const PENDING: &str = "pending";
pub const SIGNED: &str = "signed";
pub const DECLINED: &str = "declined";

/// One person who signs a leave request, in `signing_order`.
#[model(table = "leave_signers")]
#[derive(Deserialize)]
pub struct LeaveSigner {
    pub id: i64,
    pub leave_request_id: i64,
    pub role: String,
    pub name: String,
    pub email: String,
    pub signing_order: i32,
    pub external_id: Option<String>,
    pub signing_url: Option<String>,
    pub status: String,
    pub signed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(LeaveSigner)]
pub struct LeaveSignerFactory;

impl LeaveSignerFactory {
    pub fn definition(fake: &mut Faker) -> impl IntoCreate<LeaveSigner> {
        create!(LeaveSigner {
            leave_request_id: fake.number(1..=1000),
            role: PEMOHON.to_string(),
            name: fake.name(),
            email: fake.unique().email(),
            signing_order: 1,
            external_id: None,
            signing_url: None,
            status: PENDING.to_string(),
            signed_at: None,
        })
    }
}
