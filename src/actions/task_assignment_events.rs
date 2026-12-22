use laravel::Result;
use laravel::model::create;

use crate::models::task_assignment_event::{FIELD_PRE_ASSIGNED, FIELD_TAKEN_BY, SOURCE_CHANGE_DETECTION};
use crate::models::{TaskAssignmentEvent, User};

const HISTORY_LIMIT: u64 = 20;

/// Who a task pointed at: the mirrored row before a write, or what TaskMgr just sent.
#[derive(Debug, Clone, Default)]
pub struct Assignees {
    pub taken_by: Option<String>,
    pub pre_assigned: Option<String>,
}

/// Where a detected change came from; `actor` and `outbox_id` are set only for our own actions.
pub struct ChangeOrigin<'a> {
    pub source: &'a str,
    pub actor_user_id: Option<&'a str>,
    pub outbox_id: Option<i64>,
}

impl ChangeOrigin<'_> {
    pub const DETECTED: ChangeOrigin<'static> = ChangeOrigin {
        source: SOURCE_CHANGE_DETECTION,
        actor_user_id: None,
        outbox_id: None,
    };
}

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|id| !id.is_empty())
}

/// Record one event per assignee field that differs between `previous` and `incoming`.
///
/// TaskMgr has no history endpoint, so `detected_at` is when we noticed, not when it happened.
/// `previous = None` is the first sight of the task: only an existing taker is worth a row.
pub async fn record_changes(
    system: &str,
    external_id: &str,
    previous: Option<&Assignees>,
    incoming: &Assignees,
    origin: &ChangeOrigin<'_>,
) -> Result<usize> {
    let fields = [
        (
            FIELD_TAKEN_BY,
            previous.and_then(|row| present(&row.taken_by)),
            present(&incoming.taken_by),
        ),
        (
            FIELD_PRE_ASSIGNED,
            previous.and_then(|row| present(&row.pre_assigned)),
            present(&incoming.pre_assigned),
        ),
    ];

    let mut recorded = 0;
    for (field, from, to) in fields {
        let first_sight = previous.is_none();
        if from == to || (first_sight && field != FIELD_TAKEN_BY) {
            continue;
        }

        create!(TaskAssignmentEvent {
            system: system.to_string(),
            external_id: external_id.to_string(),
            field: field.to_string(),
            from_user_id: from.map(str::to_string),
            to_user_id: to.map(str::to_string),
            source: origin.source.to_string(),
            detected_at: laravel::now().timestamp(),
            actor_user_id: origin.actor_user_id.map(str::to_string),
            outbox_id: origin.outbox_id,
        })
        .await?;
        recorded += 1;
    }

    Ok(recorded)
}

#[derive(Debug, serde::Serialize)]
pub struct AssignmentEventRow {
    pub field: String,
    pub from_user_id: Option<String>,
    pub from_name: Option<String>,
    pub to_user_id: Option<String>,
    pub to_name: Option<String>,
    pub source: String,
    pub detected_at: String,
}

/// Latest events for a task, newest first. Names come from the local user directory; an unknown
/// TaskMgr id is shown as the id itself.
pub async fn recent_for_task(system: &str, external_id: &str) -> Result<Vec<AssignmentEventRow>> {
    let events = TaskAssignmentEvent::query()
        .filter(TaskAssignmentEvent::system.eq(system))
        .filter(TaskAssignmentEvent::external_id.eq(external_id))
        .order_by(TaskAssignmentEvent::detected_at.desc())
        .order_by(TaskAssignmentEvent::id.desc())
        .limit(HISTORY_LIMIT)
        .get()
        .await?;

    let ids: Vec<String> = events
        .iter()
        .flat_map(|event| [event.from_user_id.clone(), event.to_user_id.clone()])
        .flatten()
        .collect();
    let names: std::collections::HashMap<String, String> = if ids.is_empty() {
        Default::default()
    } else {
        User::query()
            .filter(User::taskmgr_user_id.is_in(ids))
            .get()
            .await?
            .into_iter()
            .filter_map(|user| Some((user.taskmgr_user_id?, user.name)))
            .collect()
    };
    let name_of = |id: &Option<String>| {
        id.as_ref()
            .map(|id| names.get(id).cloned().unwrap_or_else(|| id.clone()))
    };

    Ok(events
        .iter()
        .map(|event| AssignmentEventRow {
            field: event.field.clone(),
            from_user_id: event.from_user_id.clone(),
            from_name: name_of(&event.from_user_id),
            to_user_id: event.to_user_id.clone(),
            to_name: name_of(&event.to_user_id),
            source: event.source.clone(),
            detected_at: event.detected_at.to_string(),
        })
        .collect())
}
