//! Emails this application sends itself.

use laravel::mail::{Address, Mailable, Message};
use laravel::view::{data, view};

use crate::actions::leave_document::long_date;
use crate::models::leave_signer::PEMOHON;
use crate::models::{LeaveRequest, LeaveSigner};

/// Asks one signer to sign a leave form, in the applicant's name.
pub struct LeaveSignatureRequested {
    pub applicant: String,
    pub applicant_email: String,
    pub signer: String,
    pub signer_email: String,
    /// The signer is the applicant.
    pub own: bool,
    pub period: String,
    pub total_days: i32,
    pub url: String,
}

impl LeaveSignatureRequested {
    pub fn new(leave: &LeaveRequest, applicant: &LeaveSigner, signer: &LeaveSigner, url: String) -> Self {
        let period = if leave.start_date == leave.end_date {
            long_date(leave.start_date)
        } else {
            format!("{} – {}", long_date(leave.start_date), long_date(leave.end_date))
        };
        Self {
            applicant: applicant.name.clone(),
            applicant_email: applicant.email.clone(),
            signer: signer.name.clone(),
            signer_email: signer.email.clone(),
            own: signer.role == PEMOHON,
            period,
            total_days: leave.total_days,
            url,
        }
    }
}

impl Mailable for LeaveSignatureRequested {
    fn build(&self) -> laravel::Result<Message> {
        let config = laravel::config();
        // Only the name is the applicant's: mail from their address would fail the domain's SPF/DKIM
        // checks. Replies do go to them.
        let from = Address::new(config.mail.from.email())
            .with_name(format!("{} (via {})", self.applicant, config.app.name));
        let subject = if self.own {
            "Tanda tangani Form Cuti Anda".to_string()
        } else {
            format!("{} meminta tanda tangan Form Cuti", self.applicant)
        };

        Ok(Message::new()
            .from(from)
            .reply_to((self.applicant_email.as_str(), self.applicant.as_str()))
            .to((self.signer_email.as_str(), self.signer.as_str()))
            .subject(subject)
            .view(view(
                "mail.leave-signature-requested",
                data! {
                    applicant => self.applicant,
                    applicant_email => self.applicant_email,
                    signer => self.signer,
                    own => self.own,
                    period => self.period,
                    total_days => self.total_days,
                    url => self.url,
                },
            )))
    }
}
