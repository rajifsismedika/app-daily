//! HTTP handlers for Cuti (`/leave`): list, draft form, reusable form profile.

use crate::actions::holidays::holiday_names;
use crate::actions::leave::{
    self, HandoverRow, LeaveFields, ProfileFields, leave_detail, leave_rows, profile_for, save_profile, supervisor_json,
};
use crate::actions::leave_signing::{document_version, partial_path, queue_send, remove_request, signers_of};
use crate::actions::team;
use crate::config::services::Documenso;
use crate::models::employee_profile::{DEPARTMENTS, GENDERS, POSITIONS};
use crate::models::leave_request::{DRAFT, LEAVE_TYPES, OFFICE_LOCATIONS, PENDING_SIGNATURE, STATUSES, is_deletable};
use crate::models::leave_signer::PEMOHON;
use crate::models::{LeaveRequest, LeaveRequestPolicy, User};
use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::head::{self, Head};
use laravel::http::File;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::Valid;
use serde_json::{Value, json};
use spatie_permission::permission_to;

#[laravel::query]
pub struct LeaveScope {
    pub status: Option<String>,
    /// `YYYY-MM-DD`; requests touching `from..=to` are listed, either end may be open.
    pub from: Option<String>,
    pub to: Option<String>,
    pub scope: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ProfileInput {
    #[validate(max_length(255))]
    pub full_name: String,
    pub gender: String,
    #[validate(max_length(50))]
    pub nip: String,
    #[validate(max_length(255))]
    pub birth_place: String,
    pub birth_date: Date,
    #[validate(max_length(1000))]
    pub address: String,
    #[validate(max_length(50))]
    pub phone: String,
    #[validate(max_length(50))]
    pub office_phone: Option<String>,
    #[validate(max_length(255))]
    pub office_email: String,
    pub department_code: String,
    pub position_code: String,
}

#[laravel::input]
pub struct HandoverInput {
    #[validate(max_length(1000))]
    pub description: String,
    pub due_date: Date,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LeaveInput {
    pub leave_type: String,
    #[validate(max_length(255))]
    pub leave_type_other: Option<String>,
    pub start_date: Date,
    pub end_date: Date,
    pub return_date: Option<Date>,
    pub total_days: Option<i32>,
    #[validate(max_length(255))]
    pub replacement_name: String,
    #[validate(max_length(255))]
    pub replacement_email: String,
    pub replacement_department_code: String,
    pub replacement_position_code: String,
    pub office_location: String,
    #[validate(max_length(255))]
    pub supervisor_name: String,
    #[validate(max_length(255))]
    pub supervisor_email: String,
    #[validate(max_length(2000))]
    pub notes: String,
    #[validate(max_length(1000))]
    pub destination: String,
    #[validate(max_length(50))]
    pub leave_phone: Option<String>,
    pub handover_tasks: Vec<HandoverInput>,
    /// The form shows profile and request on one sheet, so both arrive together.
    pub profile: Option<ProfileInput>,
}

impl From<ProfileInput> for ProfileFields {
    fn from(i: ProfileInput) -> Self {
        ProfileFields {
            full_name: i.full_name,
            gender: i.gender,
            nip: i.nip,
            birth_place: i.birth_place,
            birth_date: i.birth_date,
            address: i.address,
            phone: i.phone,
            office_phone: i.office_phone,
            office_email: i.office_email,
            department_code: i.department_code,
            position_code: i.position_code,
        }
    }
}

/// Save the profile part of the sheet, if sent, and remember a supervisor the user typed.
async fn save_sheet_profile(user: &User, input: &mut LeaveInput) -> laravel::Result<()> {
    if let Some(profile) = input.profile.take() {
        let id = user.id as i64;
        save_profile(id, profile.into()).await?;
        leave::remember_supervisor(id, &input.supervisor_name, &input.supervisor_email).await?;
    }
    Ok(())
}

impl From<LeaveInput> for LeaveFields {
    fn from(i: LeaveInput) -> Self {
        LeaveFields {
            leave_type: i.leave_type,
            leave_type_other: i.leave_type_other,
            start_date: i.start_date,
            end_date: i.end_date,
            return_date: i.return_date,
            total_days: i.total_days,
            replacement_name: i.replacement_name,
            replacement_email: i.replacement_email,
            replacement_department_code: i.replacement_department_code,
            replacement_position_code: i.replacement_position_code,
            office_location: i.office_location,
            supervisor_name: i.supervisor_name,
            supervisor_email: i.supervisor_email,
            notes: i.notes,
            destination: i.destination,
            leave_phone: i.leave_phone.unwrap_or_default(),
            handover: i
                .handover_tasks
                .into_iter()
                .map(|r| HandoverRow {
                    description: r.description,
                    due_date: r.due_date,
                })
                .collect(),
        }
    }
}

async fn require_request(user: &User) -> laravel::Result<()> {
    user.authorize(permission_to("leave.request"), ()).await?;
    Ok(())
}

fn profile_json(profile: Option<crate::models::EmployeeProfile>) -> Value {
    profile.map_or(Value::Null, |p| serde_json::to_value(p).unwrap_or(Value::Null))
}

/// Shared props for the form page: profile, auto supervisor, option lists.
async fn form_props(user: &User, leave: Value) -> laravel::Result<Value> {
    let id = user.id as i64;
    Ok(json!({
        "leave": leave,
        "profile": profile_json(profile_for(id).await?),
        "supervisor": supervisor_json(id).await?,
        "leave_types": LEAVE_TYPES.iter().map(|(c, l)| json!({ "code": c, "label": l })).collect::<Vec<_>>(),
        "departments": DEPARTMENTS.iter().map(|(c, l)| json!({ "code": c, "label": l })).collect::<Vec<_>>(),
        "positions": POSITIONS.iter().map(|(c, l)| json!({ "code": c, "label": l })).collect::<Vec<_>>(),
        "office_locations": OFFICE_LOCATIONS.iter().map(|(c, l)| json!({ "code": c, "label": l })).collect::<Vec<_>>(),
        "genders": GENDERS.to_vec(),
        "holidays": holiday_names().await?,
        "default_name": user.name,
        "default_email": leave::real_email(&user.email),
    }))
}

/// GET /leave — own requests; Lead sees team + own, `?scope=all` everyone.
pub async fn index(user: Authenticated<User>, Query(q): Query<LeaveScope>) -> laravel::Result<Page> {
    require_request(&user).await?;

    let own = user.id as i64;
    let view = team::scope_view(&user, q.scope.as_deref()).await?;
    let day = |value: Option<String>| value.and_then(|v| v.parse::<Date>().ok());
    let (from, to) = (day(q.from), day(q.to));
    let status = q.status.filter(|s| !s.is_empty() && STATUSES.contains(&s.as_str()));

    let mut query = LeaveRequest::query();
    if let Some(mut ids) = view.visible.clone() {
        ids.push(own);
        query = query.filter(LeaveRequest::employee_id.is_in(ids));
    }
    let mut leaves = query
        .order_by(LeaveRequest::start_date.desc())
        .order_by(LeaveRequest::id.desc())
        .get()
        .await?;

    // Offer only the statuses this viewer has, taken before the filters so the choices stay put.
    let statuses: Vec<&str> = STATUSES
        .into_iter()
        .filter(|code| leaves.iter().any(|leave| leave.status == *code))
        .collect();
    leaves.retain(|leave| {
        status.as_ref().is_none_or(|code| leave.status == *code)
            && from.is_none_or(|from| leave.end_date >= from)
            && to.is_none_or(|to| leave.start_date <= to)
    });

    let may_delete = user.can(permission_to("leave.delete"), ()).await.unwrap_or(false);
    let manages = user.can(permission_to("leave.manage"), ()).await.unwrap_or(false);
    let deletable: Vec<bool> = leaves
        .iter()
        .map(|leave| may_delete && (manages || leave.employee_id == own) && is_deletable(leave))
        .collect();
    let mut rows = leave_rows(leaves).await?;
    for (row, can_delete) in rows.iter_mut().zip(deletable) {
        row["can_delete"] = json!(can_delete);
    }

    head::merge(Head::new().title("Cuti"));
    Ok(inertia::render(
        "Leave/Index",
        props! {
            leaves => rows,
            status_filter => status.unwrap_or_default(),
            from => from.map(|d| d.to_string()).unwrap_or_default(),
            to => to.map(|d| d.to_string()).unwrap_or_default(),
            statuses,
            is_lead => view.is_lead,
            scope => view.name,
            team_size => view.team_size,
            has_profile => profile_for(own).await?.is_some(),
        },
    ))
}

/// GET /leave/new
pub async fn create(user: Authenticated<User>) -> laravel::Result<Page> {
    require_request(&user).await?;
    head::merge(Head::new().title("Ajukan Cuti"));
    Ok(inertia::render("Leave/Form", form_props(&user, Value::Null).await?))
}

/// POST /leave
pub async fn store(user: Authenticated<User>, Valid(mut input): Valid<LeaveInput>) -> laravel::Result<Redirect> {
    require_request(&user).await?;
    save_sheet_profile(&user, &mut input).await?;
    let leave = leave::create_draft(user.id as i64, input.into()).await?;
    Ok(Redirect::to(format!("/leave/{}", leave.id)).with("success", "Draf cuti disimpan."))
}

/// GET /leave/{leave_request}
pub async fn show(user: Authenticated<User>, leave: LeaveRequest) -> laravel::Result<Page> {
    user.authorize(LeaveRequestPolicy::view, &leave).await?;

    // A signing link is a bearer secret: only its owner (the applicant, for their own signature) sees it.
    let owner = leave.employee_id == user.id as i64;
    let signers: Vec<Value> = signers_of(leave.id)
        .await?
        .into_iter()
        .map(|s| {
            let url = if owner && s.role == PEMOHON {
                s.signing_url.clone()
            } else {
                None
            };
            json!({
                "role": s.role, "name": s.name, "email": s.email, "status": s.status,
                "signing_order": s.signing_order, "signed_at": s.signed_at, "signing_url": url,
            })
        })
        .collect();

    head::merge(Head::new().title("Detail Cuti"));
    Ok(inertia::render(
        "Leave/Show",
        props! {
            leave => leave_detail(&leave).await?,
            signers,
            can_edit => LeaveRequestPolicy::update(&user, &leave).await.allowed(),
            can_send => LeaveRequestPolicy::send(&user, &leave).await.allowed(),
            can_delete => LeaveRequestPolicy::delete(&user, &leave).await.allowed(),
            document_version => document_version(&leave).await,
        },
    ))
}

/// GET /leave/{leave_request}/edit
pub async fn edit(user: Authenticated<User>, leave: LeaveRequest) -> laravel::Result<Page> {
    user.authorize(LeaveRequestPolicy::update, &leave).await?;
    let detail = leave_detail(&leave).await?;

    head::merge(Head::new().title("Ubah Cuti"));
    Ok(inertia::render("Leave/Form", form_props(&user, detail).await?))
}

/// PUT /leave/{leave_request}
pub async fn update(
    user: Authenticated<User>,
    leave: LeaveRequest,
    Valid(mut input): Valid<LeaveInput>,
) -> laravel::Result<Redirect> {
    user.authorize(LeaveRequestPolicy::update, &leave).await?;
    save_sheet_profile(&user, &mut input).await?;
    let leave = leave::update_draft(leave, input.into()).await?;
    Ok(Redirect::to(format!("/leave/{}", leave.id)).with("success", "Draf cuti diperbarui."))
}

/// PUT /leave/profile — create or update the caller's reusable form profile.
pub async fn update_profile(user: Authenticated<User>, Valid(i): Valid<ProfileInput>) -> laravel::Result<Redirect> {
    require_request(&user).await?;
    save_profile(user.id as i64, i.into()).await?;
    Ok(Redirect::back().with("success", "Profil formulir disimpan."))
}

/// GET /leave/{leave_request}/document — the confirmed PDF, or a fresh preview of the draft.
pub async fn document(user: Authenticated<User>, leave: LeaveRequest) -> laravel::Result<File> {
    user.authorize(LeaveRequestPolicy::view, &leave).await?;
    if let Some(path) = leave.signed_document_path.as_deref() {
        return Ok(File::new(path.to_string()).content_type("application/pdf"));
    }
    let partial = partial_path(leave.id);
    if leave.status == PENDING_SIGNATURE && partial.exists() {
        return Ok(File::new(partial.to_string_lossy().into_owned()).content_type("application/pdf"));
    }
    if let Some(path) = leave.document_path.as_deref().filter(|_| leave.status != DRAFT) {
        return Ok(File::new(path.to_string()).content_type("application/pdf"));
    }
    let path = leave::preview_pdf(&leave).await?;
    Ok(File::new(path.to_string_lossy().into_owned())
        .content_type("application/pdf")
        .delete_after_send())
}

/// POST /leave/{leave_request}/confirm — freeze the draft and generate the PDF.
pub async fn confirm(user: Authenticated<User>, leave: LeaveRequest) -> laravel::Result<Redirect> {
    user.authorize(LeaveRequestPolicy::update, &leave).await?;
    let id = leave.id;
    match leave::confirm(leave, user.id as i64).await {
        Ok(_) => Ok(Redirect::to(format!("/leave/{id}")).with("success", "Pengajuan dikonfirmasi, PDF dibuat.")),
        Err(error) => Ok(Redirect::back().with("error", error.to_string())),
    }
}

/// POST /leave/{leave_request}/send — freeze a draft into a PDF if needed, then queue it for signing.
pub async fn send(user: Authenticated<User>, leave: LeaveRequest) -> laravel::Result<Redirect> {
    user.authorize(LeaveRequestPolicy::send, &leave).await?;
    let id = leave.id;
    let leave = if leave.status == DRAFT {
        match leave::confirm(leave, user.id as i64).await {
            Ok(leave) => leave,
            Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
        }
    } else {
        leave
    };
    queue_send(leave, user.id as i64).await?;
    Ok(Redirect::to(format!("/leave/{id}")).with(
        "success",
        "Dikirim untuk tanda tangan. Penanda tangan akan menerima email.",
    ))
}

/// DELETE /leave/{leave_request} — remove the request here and its document at the signing provider.
pub async fn destroy(
    user: Authenticated<User>,
    documenso: Section<Documenso>,
    leave: LeaveRequest,
) -> laravel::Result<Redirect> {
    user.authorize(LeaveRequestPolicy::delete, &leave).await?;
    match remove_request(leave, user.id as i64, &documenso).await {
        Ok(()) => Ok(Redirect::to("/leave").with("success", "Pengajuan cuti dihapus.")),
        Err(error) => Ok(Redirect::back().with("error", error.to_string())),
    }
}
