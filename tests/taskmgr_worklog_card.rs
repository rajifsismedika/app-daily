//! The worklog card parser and row matcher, driven by the real TaskMgr pages saved in
//! `tests/fixtures/taskmgr/`.

use std::collections::HashSet;

use app::integration::taskmgr::{RowMatch, WantedRow, parse_card};

const AFTER_CREATE: &str = include_str!("fixtures/taskmgr/worklog_card_after_create.html");
const AFTER_EDIT: &str = include_str!("fixtures/taskmgr/worklog_card_after_edit.html");

fn wanted(date: &str, hours: &str, description: &str, authors: &[&str]) -> WantedRow {
    WantedRow {
        date: date.to_string(),
        hours: hours.to_string(),
        description: description.to_string(),
        authors: authors.iter().map(|author| author.to_string()).collect(),
    }
}

fn claimed(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

#[test]
fn the_card_after_a_create_lists_every_row_with_trx_and_author() {
    let card = parse_card(AFTER_CREATE).expect("the fixture holds the card");

    assert_eq!(card.rows.len(), 5);
    let ids: Vec<&str> = card.rows.iter().map(|row| row.trx_id.as_str()).collect();
    assert_eq!(ids, ["133782", "133739", "133717", "133715", "152043"]);

    let created = card.row("152043").expect("the new row");
    assert_eq!(created.date, "2026-05-01");
    assert_eq!(created.description, "Test");
    assert_eq!(created.hours, "1");
    assert_eq!(created.author, "Rajif");
    assert!(!created.edited);
}

#[test]
fn the_card_after_an_edit_marks_the_row_edited_and_keeps_its_text_clean() {
    let card = parse_card(AFTER_EDIT).expect("the fixture holds the card");

    let edited = card.row("152043").expect("the edited row");
    assert!(edited.edited);
    assert_eq!(
        edited.description, "Test Edit",
        "the (edited) marker is not part of the text"
    );
    assert_eq!(edited.hours, "1");
    assert!(!card.row("133782").expect("untouched row").edited);
}

#[test]
fn a_body_without_the_card_is_not_a_card() {
    assert!(parse_card("<html><body>Forbidden</body></html>").is_none());
    assert!(parse_card("").is_none());
}

#[test]
fn a_new_row_is_found_by_date_hours_description_and_author() {
    let card = parse_card(AFTER_CREATE).expect("card");
    let known = claimed(&["133782", "133739", "133717", "133715"]);

    let found = card.find_unclaimed(&wanted("2026-05-01", "1.00", "test", &["Rajif"]), &known);
    assert!(matches!(found, RowMatch::One(ref row) if row.trx_id == "152043"));

    assert_eq!(
        card.find_unclaimed(&wanted("2026-05-01", "1.00", "Test", &["Someone Else"]), &known),
        RowMatch::None,
        "another author's row is not ours"
    );
    assert_eq!(
        card.find_unclaimed(&wanted("2026-05-01", "2.00", "Test", &["Rajif"]), &known),
        RowMatch::None,
        "other hours"
    );
    assert_eq!(
        card.find_unclaimed(&wanted("2026-05-02", "1.00", "Test", &[]), &known),
        RowMatch::None,
        "other date"
    );
}

#[test]
fn a_row_that_already_belongs_to_an_entry_is_never_matched_again() {
    let card = parse_card(AFTER_CREATE).expect("card");

    let found = card.find_unclaimed(&wanted("2026-05-01", "1.00", "Test", &["Rajif"]), &claimed(&["152043"]));

    assert_eq!(found, RowMatch::None);
}

#[test]
fn two_identical_unclaimed_rows_are_ambiguous_and_nothing_is_picked() {
    let first = parse_card(AFTER_CREATE).expect("card");

    let mut rows = first.rows.clone();
    let mut copy = first.row("152043").expect("row").clone();
    copy.trx_id = "152099".to_string();
    rows.push(copy);
    let card = app::integration::taskmgr::WorklogCard { rows };

    let found = card.find_unclaimed(&wanted("2026-05-01", "1", "Test", &["Rajif"]), &HashSet::new());
    assert_eq!(found, RowMatch::Several);

    let found = card.find_unclaimed(&wanted("2026-05-01", "1", "Test", &["Rajif"]), &claimed(&["152043"]));
    assert!(
        matches!(found, RowMatch::One(ref row) if row.trx_id == "152099"),
        "claiming one leaves the other"
    );
}

#[test]
fn html_entities_in_descriptions_are_decoded() {
    let html = AFTER_CREATE.replace(
        "<td>\n                    Test\n                </td>",
        "<td>Fix &amp; tune &#39;API&#39; &lt;v2&gt;</td>",
    );
    let card = parse_card(&html).expect("card");

    let row = card.row("152043").expect("row");
    assert_eq!(row.description, "Fix & tune 'API' <v2>");
}
