//! Domain actions for leave (Cuti): reusable form profile, draft requests and the Form PTK rows.
//! Signing and PDF steps arrive in later slices; everything here is local data.

use crate::actions::leave_document::{DocumentData, generate_pdf, storage_dir};
use crate::models::employee_profile::{GENDERS, is_department, is_position};
use crate::models::leave_request::is_office_location;
use crate::models::leave_request::{CONFIRMED, DRAFT, is_leave_type, leave_type_label};
use crate::models::{AuditEvent, EmployeeProfile, LeaveHandoverTask, LeaveRequest, TeamMember, User};
use laravel::model::{create, update};
use laravel::time::civil::Date;
use laravel::validation::invalid;
use laravel::{Error, Result, db};
use serde_json::{Value, json};
use std::collections::HashMap;

pub const MAX_HANDOVER_ROWS: usize = 10;

pub struct ProfileFields {
    pub full_name: String,
    pub gender: String,
    pub nip: String,
    pub birth_place: String,
    pub birth_date: Date,
    pub address: String,
    pub phone: String,
    pub office_phone: Option<String>,
    pub office_email: String,
    pub department_code: String,
    pub position_code: String,
}

pub struct HandoverRow {
    pub description: String,
    pub due_date: Date,
}

pub struct LeaveFields {
    pub leave_type: String,
    pub leave_type_other: Option<String>,
    pub start_date: Date,
    pub end_date: Date,
    /// `None` = next working day after `end_date`.
    pub return_date: Option<Date>,
    pub replacement_name: String,
    pub replacement_email: String,
    pub replacement_department_code: String,
    pub replacement_position_code: String,
    pub office_location: String,
    pub supervisor_name: String,
    pub supervisor_email: String,
    pub notes: String,
    pub destination: String,
    pub leave_phone: String,
    pub handover: Vec<HandoverRow>,
}

/// Working days (Mon-Fri) from `start` to `end`, both inclusive. Public holidays are not known to the app.
pub fn working_days(start: Date, end: Date) -> i32 {
    let mut count = 0;
    let mut day = start;
    while day <= end {
        if day.weekday().to_monday_zero_offset() < 5 {
            count += 1;
        }
        match day.tomorrow() {
            Ok(next) => day = next,
            Err(_) => break,
        }
    }
    count
}

/// First working day strictly after `date`.
pub fn next_working_day(date: Date) -> Date {
    let mut day = date;
    loop {
        match day.tomorrow() {
            Ok(next) => day = next,
            Err(_) => return day,
        }
        if day.weekday().to_monday_zero_offset() < 5 {
            return day;
        }
    }
}

pub async fn profile_for(employee_id: i64) -> Result<Option<EmployeeProfile>> {
    EmployeeProfile::query()
        .filter(EmployeeProfile::employee_id.eq(employee_id))
        .first()
        .await
}

/// The employee's supervisor is the Lead who monitors them (`team_members`). `None` when nobody does.
// ponytail: single Lead per team today, so first row wins; add a chooser if teams get several Leads.
pub async fn supervisor_for(employee_id: i64) -> Result<Option<User>> {
    let row = TeamMember::query()
        .filter(TeamMember::employee_id.eq(employee_id))
        .order_by(TeamMember::id)
        .first()
        .await?;
    match row {
        Some(row) => User::find(row.lead_id as u64).await,
        None => Ok(None),
    }
}

/// Create the profile on first use, update it afterwards.
pub async fn save_profile(employee_id: i64, f: ProfileFields) -> Result<EmployeeProfile> {
    for (field, value) in [
        ("full_name", &f.full_name),
        ("nip", &f.nip),
        ("birth_place", &f.birth_place),
        ("address", &f.address),
        ("phone", &f.phone),
        ("office_email", &f.office_email),
    ] {
        if value.trim().is_empty() {
            invalid!(field.to_string() => "Wajib diisi");
        }
    }
    if !GENDERS.contains(&f.gender.as_str()) {
        invalid!(gender => "Jenis kelamin tidak valid");
    }
    if !is_department(&f.department_code) {
        invalid!(department_code => "Departemen tidak valid");
    }
    if !is_position(&f.position_code) {
        invalid!(position_code => "Jabatan tidak valid");
    }
    if !f.office_email.contains('@') {
        invalid!(office_email => "Email tidak valid");
    }

    let office_phone = f.office_phone.filter(|v| !v.trim().is_empty());

    match profile_for(employee_id).await? {
        Some(mut profile) => {
            update! {
                profile {
                    full_name: f.full_name,
                    gender: f.gender,
                    nip: f.nip,
                    birth_place: f.birth_place,
                    birth_date: f.birth_date,
                    address: f.address,
                    phone: f.phone,
                    office_phone,
                    office_email: f.office_email,
                    department_code: f.department_code,
                    position_code: f.position_code,
                }
            }
            .await?;
            Ok(profile)
        }
        None => {
            create!(EmployeeProfile {
                employee_id,
                full_name: f.full_name,
                gender: f.gender,
                nip: f.nip,
                birth_place: f.birth_place,
                birth_date: f.birth_date,
                address: f.address,
                phone: f.phone,
                office_phone,
                office_email: f.office_email,
                department_code: f.department_code,
                position_code: f.position_code,
                supervisor_name: String::new(),
                supervisor_email: String::new(),
            })
            .await
        }
    }
}

/// Remember the supervisor for later requests. Existing requests keep their own copy.
pub async fn save_supervisor(employee_id: i64, name: String, email: String) -> Result<()> {
    let (name, email) = (name.trim().to_string(), email.trim().to_string());
    if name.is_empty() {
        invalid!(supervisor_name => "Wajib diisi");
    }
    if !email.contains('@') {
        invalid!(supervisor_email => "Email tidak valid");
    }
    let Some(mut profile) = profile_for(employee_id).await? else {
        invalid!(profile => "Simpan profil formulir dulu");
    };
    update! { profile { supervisor_name: name, supervisor_email: email } }.await?;
    Ok(())
}

struct Checked {
    total_days: i32,
    return_date: Date,
}

async fn check(employee_id: i64, f: &LeaveFields) -> Result<Checked> {
    let Some(profile) = profile_for(employee_id).await? else {
        invalid!(profile => "Lengkapi profil formulir dulu");
    };
    let profile_email = profile.office_email;
    if !is_leave_type(&f.leave_type) {
        invalid!(leave_type => "Jenis cuti tidak valid");
    }
    if f.leave_type == "other" && f.leave_type_other.as_deref().is_none_or(|v| v.trim().is_empty()) {
        invalid!(leave_type_other => "Isi jenis cuti");
    }
    // `leave_phone` is not on the printed form, so it may be empty (stored as "").
    for (field, value) in [("notes", &f.notes), ("destination", &f.destination)] {
        if value.trim().is_empty() {
            invalid!(field.to_string() => "Wajib diisi");
        }
    }
    if f.end_date < f.start_date {
        invalid!(end_date => "Tanggal selesai tidak boleh sebelum tanggal mulai");
    }
    let total_days = working_days(f.start_date, f.end_date);
    if total_days == 0 {
        invalid!(end_date => "Rentang tanggal tidak mencakup hari kerja");
    }
    let return_date = f.return_date.unwrap_or_else(|| next_working_day(f.end_date));
    if return_date <= f.end_date {
        invalid!(return_date => "Tanggal masuk harus setelah tanggal selesai");
    }
    for (field, value) in [
        ("replacement_name", &f.replacement_name),
        ("supervisor_name", &f.supervisor_name),
    ] {
        if value.trim().is_empty() {
            invalid!(field.to_string() => "Wajib diisi");
        }
    }
    for (field, value) in [
        ("replacement_email", &f.replacement_email),
        ("supervisor_email", &f.supervisor_email),
    ] {
        if !value.contains('@') {
            invalid!(field.to_string() => "Email tidak valid");
        }
    }
    if !is_department(&f.replacement_department_code) {
        invalid!(replacement_department_code => "Departemen pengganti tidak valid");
    }
    if !is_position(&f.replacement_position_code) {
        invalid!(replacement_position_code => "Jabatan pengganti tidak valid");
    }
    if !is_office_location(&f.office_location) {
        invalid!(office_location => "Lokasi kerja tidak valid");
    }
    if profile_email.eq_ignore_ascii_case(f.replacement_email.trim()) {
        invalid!(replacement_email => "Pengganti tidak boleh diri sendiri");
    }
    if f.handover.is_empty() {
        invalid!(handover_tasks => "Isi minimal satu baris Form PTK");
    }
    if f.handover.len() > MAX_HANDOVER_ROWS {
        invalid!(handover_tasks => format!("Maksimal {MAX_HANDOVER_ROWS} baris Form PTK"));
    }
    for (i, row) in f.handover.iter().enumerate() {
        if row.description.trim().is_empty() {
            invalid!(format!("handover_tasks.{i}.description") => "Wajib diisi");
        }
    }

    Ok(Checked {
        total_days,
        return_date,
    })
}

async fn replace_handover(leave_request_id: i64, rows: Vec<HandoverRow>) -> Result<()> {
    LeaveHandoverTask::query()
        .filter(LeaveHandoverTask::leave_request_id.eq(leave_request_id))
        .delete()
        .await?;
    for (i, row) in rows.into_iter().enumerate() {
        create!(LeaveHandoverTask {
            leave_request_id,
            position: (i + 1) as i32,
            description: row.description,
            due_date: row.due_date,
        })
        .await?;
    }
    Ok(())
}

/// Blank supervisor fields fall back to the saved supervisor, then the team Lead; typed values are kept.
async fn with_default_supervisor(employee_id: i64, mut f: LeaveFields) -> Result<LeaveFields> {
    let saved = profile_for(employee_id)
        .await?
        .map(|p| (p.supervisor_name, p.supervisor_email))
        .filter(|(name, _)| !name.is_empty());
    let default = match saved {
        Some(saved) => Some(saved),
        None => supervisor_for(employee_id).await?.map(|u| (u.name, u.email)),
    };
    let Some((name, email)) = default else { return Ok(f) };
    if f.supervisor_name.trim().is_empty() {
        f.supervisor_name = name;
    }
    if f.supervisor_email.trim().is_empty() {
        f.supervisor_email = email;
    }
    Ok(f)
}

pub async fn create_draft(employee_id: i64, f: LeaveFields) -> Result<LeaveRequest> {
    let f = with_default_supervisor(employee_id, f).await?;
    let c = check(employee_id, &f).await?;
    let leave_other = if f.leave_type == "other" {
        f.leave_type_other.clone()
    } else {
        None
    };

    let leave = db::transaction(async move |_tx| {
        let leave = create!(LeaveRequest {
            employee_id,
            supervisor_name: f.supervisor_name,
            supervisor_email: f.supervisor_email,
            replacement_name: f.replacement_name,
            replacement_email: f.replacement_email,
            replacement_department_code: f.replacement_department_code,
            replacement_position_code: f.replacement_position_code,
            office_location: f.office_location,
            leave_type: f.leave_type,
            leave_type_other: leave_other,
            start_date: f.start_date,
            end_date: f.end_date,
            total_days: c.total_days,
            return_date: c.return_date,
            notes: f.notes,
            destination: f.destination,
            leave_phone: f.leave_phone,
            status: DRAFT.to_string(),
            profile_snapshot: None::<Value>,
            document_path: None::<String>,
            signed_document_path: None::<String>,
            submitted_at: None,
            completed_at: None,
            last_error: None::<String>,
        })
        .await?;
        replace_handover(leave.id, f.handover).await?;
        Ok(leave)
    })
    .await?;

    log_audit(employee_id, "create", leave.id, json!({ "status": leave.status })).await?;
    Ok(leave)
}

/// Caller has already authorized `LeaveRequestPolicy::update` (owner + draft).
pub async fn update_draft(mut leave: LeaveRequest, f: LeaveFields) -> Result<LeaveRequest> {
    let employee_id = leave.employee_id;
    let f = with_default_supervisor(employee_id, f).await?;
    let c = check(employee_id, &f).await?;
    let leave_other = if f.leave_type == "other" {
        f.leave_type_other.clone()
    } else {
        None
    };
    let id = leave.id;

    let leave = db::transaction(async move |_tx| {
        update! {
            leave {
                supervisor_name: f.supervisor_name,
                supervisor_email: f.supervisor_email,
                replacement_name: f.replacement_name,
                replacement_email: f.replacement_email,
                replacement_department_code: f.replacement_department_code,
                replacement_position_code: f.replacement_position_code,
                office_location: f.office_location,
                leave_type: f.leave_type,
                leave_type_other: leave_other,
                start_date: f.start_date,
                end_date: f.end_date,
                total_days: c.total_days,
                return_date: c.return_date,
                notes: f.notes,
                destination: f.destination,
                leave_phone: f.leave_phone,
            }
        }
        .await?;
        replace_handover(id, f.handover).await?;
        Ok(leave)
    })
    .await?;

    log_audit(employee_id, "update", leave.id, json!({ "status": leave.status })).await?;
    Ok(leave)
}

async fn log_audit(actor_id: i64, action: &str, target_id: i64, after: Value) -> Result<()> {
    create!(AuditEvent {
        actor_employee_id: actor_id,
        action: action.to_string(),
        target_type: "leave_request".to_string(),
        target_id,
        before: None::<Value>,
        after: Some(after),
    })
    .await?;
    Ok(())
}

async fn names(ids: Vec<i64>) -> Result<HashMap<i64, (String, String)>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let users = User::query()
        .filter(User::id.is_in(ids.into_iter().map(|id| id as u64).collect::<Vec<_>>()))
        .get()
        .await?;
    Ok(users.into_iter().map(|u| (u.id as i64, (u.name, u.email))).collect())
}

/// Rows for the list page; adds applicant / replacement names.
pub async fn leave_rows(leaves: Vec<LeaveRequest>) -> Result<Vec<Value>> {
    let map = names(leaves.iter().map(|l| l.employee_id).collect()).await?;
    let name = |id: i64| map.get(&id).map(|n| n.0.clone()).unwrap_or_default();
    leaves
        .into_iter()
        .map(|leave| {
            let mut row = serde_json::to_value(&leave).map_err(Error::from)?;
            row["leave_type_label"] = json!(leave_type_label(&leave.leave_type));
            row["employee_name"] = json!(name(leave.employee_id));
            Ok(row)
        })
        .collect()
}

pub async fn handover_rows(leave_request_id: i64) -> Result<Vec<LeaveHandoverTask>> {
    LeaveHandoverTask::query()
        .filter(LeaveHandoverTask::leave_request_id.eq(leave_request_id))
        .order_by(LeaveHandoverTask::position)
        .get()
        .await
}

/// Team Lead as the default supervisor: `{ name, email }` or `null`. The user may overwrite it.
pub async fn supervisor_json(employee_id: i64) -> Result<Value> {
    Ok(match supervisor_for(employee_id).await? {
        Some(u) => json!({ "name": u.name, "email": u.email }),
        None => Value::Null,
    })
}

/// Detail payload: request + names + Form PTK rows.
pub async fn leave_detail(leave: &LeaveRequest) -> Result<Value> {
    let map = names(vec![leave.employee_id]).await?;
    let get = |id: i64| map.get(&id).cloned().unwrap_or_default();
    let mut row = serde_json::to_value(leave).map_err(Error::from)?;
    row["leave_type_label"] = json!(leave_type_label(&leave.leave_type));
    row["employee_name"] = json!(get(leave.employee_id).0);
    row["handover_tasks"] = serde_json::to_value(handover_rows(leave.id).await?).map_err(Error::from)?;
    Ok(row)
}

/// Everything the PDF needs. A confirmed request renders from its frozen profile snapshot.
async fn document_data(leave: &LeaveRequest) -> Result<DocumentData> {
    let profile = match &leave.profile_snapshot {
        Some(snapshot) => serde_json::from_value(snapshot.clone()).map_err(Error::from)?,
        None => profile_for(leave.employee_id)
            .await?
            .ok_or_else(|| Error::msg("Profil formulir belum diisi"))?,
    };
    Ok(DocumentData {
        profile,
        leave: leave.clone(),
        handover: handover_rows(leave.id).await?,
    })
}

/// Render a throwaway PDF from the current draft. The caller serves it with `delete_after_send`.
pub async fn preview_pdf(leave: &LeaveRequest) -> Result<std::path::PathBuf> {
    let out = storage_dir().join(format!("preview-{}.pdf", leave.id));
    generate_pdf(&document_data(leave).await?, &out).await?;
    Ok(out)
}

/// Lock a draft: freeze the profile, render the PDF, mark `confirmed`.
/// The PDF is made first, so a failed conversion leaves the draft untouched.
pub async fn confirm(mut leave: LeaveRequest, actor_id: i64) -> Result<LeaveRequest> {
    if leave.status != DRAFT {
        invalid!(status => "Hanya draf yang bisa dikonfirmasi");
    }
    let profile = profile_for(leave.employee_id)
        .await?
        .ok_or_else(|| Error::msg("Profil formulir belum diisi"))?;
    let snapshot = serde_json::to_value(&profile).map_err(Error::from)?;

    let mut frozen = leave.clone();
    frozen.profile_snapshot = Some(snapshot.clone());
    let out = storage_dir().join(format!("{}.pdf", leave.id));
    generate_pdf(&document_data(&frozen).await?, &out).await?;

    update! {
        leave {
            status: CONFIRMED.to_string(),
            profile_snapshot: Some(snapshot),
            document_path: Some(out.to_string_lossy().into_owned()),
            submitted_at: Some(laravel::now().timestamp()),
            last_error: None::<String>,
        }
    }
    .await?;
    log_audit(actor_id, "confirm", leave.id, json!({ "status": leave.status })).await?;
    Ok(leave)
}
