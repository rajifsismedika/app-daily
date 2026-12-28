//! Shared fake for the TaskMgr worklog web form: it answers like the real card does, so tests
//! exercise the proof the app reads out of the card instead of a bare "sent".
#![expect(
    dead_code,
    reason = "the shared fake exposes helpers that only some test crates call"
)]

use std::sync::{Arc, Mutex};

use app::integration::taskmgr::{
    CardOutcome, CardRow, WebLoginOutcome, WebSession, WorklogCard, WorklogGateway, WorklogOutcome, WorklogSubmission,
};

/// How the fake answers a create or edit post.
#[derive(Clone)]
pub enum Reply {
    /// Apply the post to the fake card, like TaskMgr does, and answer with the card.
    Echo,
    /// 2xx with the card left as it was (an htmx refusal).
    Unchanged,
    /// Any other outcome, verbatim.
    Raw(WorklogOutcome),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub kind: &'static str,
    pub cookie: String,
    pub csrf_token: String,
    pub task_external_id: String,
    pub trx_id: Option<String>,
    pub hours: String,
    pub work_date: String,
    pub description: String,
}

struct State {
    create: Reply,
    update: Reply,
    card: Option<CardOutcome>,
    rows: Vec<CardRow>,
    next_trx: u64,
    author: String,
    calls: Vec<Call>,
}

#[derive(Clone)]
pub struct FakeGateway(Arc<Mutex<State>>);

pub fn row(trx: &str, date: &str, hours: &str, description: &str, author: &str) -> CardRow {
    CardRow {
        date: date.to_string(),
        description: description.to_string(),
        hours: hours.to_string(),
        trx_id: trx.to_string(),
        author: author.to_string(),
        edited: false,
    }
}

impl FakeGateway {
    pub fn new(author: &str) -> Self {
        Self(Arc::new(Mutex::new(State {
            create: Reply::Echo,
            update: Reply::Echo,
            card: None,
            rows: Vec::new(),
            next_trx: 152_100,
            author: author.to_string(),
            calls: Vec::new(),
        })))
    }

    pub fn creating(self, reply: Reply) -> Self {
        self.0.lock().expect("state").create = reply;
        self
    }

    pub fn updating(self, reply: Reply) -> Self {
        self.0.lock().expect("state").update = reply;
        self
    }

    pub fn with_rows(self, rows: Vec<CardRow>) -> Self {
        self.0.lock().expect("state").rows = rows;
        self
    }

    /// Force what a card read answers, instead of the fake card.
    pub fn reading(self, outcome: CardOutcome) -> Self {
        self.0.lock().expect("state").card = Some(outcome);
        self
    }

    pub fn calls(&self) -> Vec<Call> {
        self.0.lock().expect("state").calls.clone()
    }

    pub fn calls_of(&self, kind: &str) -> Vec<Call> {
        self.calls().into_iter().filter(|call| call.kind == kind).collect()
    }

    pub fn rows(&self) -> Vec<CardRow> {
        self.0.lock().expect("state").rows.clone()
    }
}

fn record(state: &mut State, kind: &'static str, session: &WebSession, trx: Option<&str>, w: &WorklogSubmission) {
    state.calls.push(Call {
        kind,
        cookie: session.cookie.clone(),
        csrf_token: session.csrf_token.clone(),
        task_external_id: w.task_external_id.clone(),
        trx_id: trx.map(str::to_string),
        hours: w.hours.clone(),
        work_date: w.work_date.clone(),
        description: w.description.clone(),
    });
}

impl WorklogGateway for FakeGateway {
    async fn login(&self, _base_url: &str, _username: &str, _password: &str) -> WebLoginOutcome {
        WebLoginOutcome::Failed("delivery never logs in".to_string())
    }

    fn post_worklog(
        &self,
        _base_url: &str,
        session: &WebSession,
        worklog: &WorklogSubmission,
    ) -> impl std::future::Future<Output = WorklogOutcome> + Send {
        let mut state = self.0.lock().expect("state");
        record(&mut state, "create", session, None, worklog);

        let outcome = match state.create.clone() {
            Reply::Raw(outcome) => outcome,
            Reply::Unchanged => WorklogOutcome::Sent(WorklogCard {
                rows: state.rows.clone(),
            }),
            Reply::Echo => {
                let trx = state.next_trx.to_string();
                state.next_trx += 1;
                let author = state.author.clone();
                state.rows.push(row(
                    &trx,
                    &worklog.work_date,
                    &worklog.hours,
                    &worklog.description,
                    &author,
                ));
                WorklogOutcome::Sent(WorklogCard {
                    rows: state.rows.clone(),
                })
            }
        };

        async move { outcome }
    }

    fn update_worklog(
        &self,
        _base_url: &str,
        session: &WebSession,
        trx_id: &str,
        worklog: &WorklogSubmission,
    ) -> impl std::future::Future<Output = WorklogOutcome> + Send {
        let mut state = self.0.lock().expect("state");
        record(&mut state, "update", session, Some(trx_id), worklog);

        let outcome = match state.update.clone() {
            Reply::Raw(outcome) => outcome,
            Reply::Unchanged => WorklogOutcome::Sent(WorklogCard {
                rows: state.rows.clone(),
            }),
            Reply::Echo => {
                if let Some(existing) = state.rows.iter_mut().find(|row| row.trx_id == trx_id) {
                    existing.date = worklog.work_date.clone();
                    existing.hours = worklog.hours.clone();
                    existing.description = worklog.description.clone();
                    existing.edited = true;
                }
                WorklogOutcome::Sent(WorklogCard {
                    rows: state.rows.clone(),
                })
            }
        };

        async move { outcome }
    }

    fn read_card(
        &self,
        _base_url: &str,
        session: &WebSession,
        task_external_id: &str,
    ) -> impl std::future::Future<Output = CardOutcome> + Send {
        let mut state = self.0.lock().expect("state");
        state.calls.push(Call {
            kind: "read",
            cookie: session.cookie.clone(),
            csrf_token: session.csrf_token.clone(),
            task_external_id: task_external_id.to_string(),
            trx_id: None,
            hours: String::new(),
            work_date: String::new(),
            description: String::new(),
        });
        let outcome = state.card.clone().unwrap_or_else(|| {
            CardOutcome::Card(WorklogCard {
                rows: state.rows.clone(),
            })
        });

        async move { outcome }
    }
}

/// The card as TaskMgr renders it, reduced to the table the parser reads.
pub fn card_html(rows: &[CardRow]) -> String {
    let body: String = rows
        .iter()
        .map(|row| {
            let edited = if row.edited {
                "<span class=\"text-muted\" title=\"Edited 1 time\">(edited)</span>"
            } else {
                ""
            };
            format!(
                "<tr><td class=\"text-mono\">{}</td><td>\n {} {edited}\n</td><td style=\"text-align:right\">{}</td>\
                 <td><span class=\"badge-done-label\">created</span></td><td class=\"text-mono\">#{}</td>\
                 <td>{}</td><td><div><button>x</button></div></td></tr>",
                row.date, row.description, row.hours, row.trx_id, row.author
            )
        })
        .collect();

    format!(
        "<div class=\"card\" id=\"odoo-card\"><table><thead><tr><th>Date</th></tr></thead><tbody>{body}</tbody></table></div>"
    )
}
