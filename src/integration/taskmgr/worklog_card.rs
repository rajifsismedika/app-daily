//! Reading the TaskMgr worklog card (`<div class="card" id="odoo-card">`).
//!
//! Contract assumption: the web form answers a create/edit post with 200 and the whole card, but the
//! shape of a refusal is unknown and htmx can answer 200 on one too. So a post only counts as done
//! when the returned card proves it: a matching new row (create) or the row now showing the
//! submitted values (edit). The card rows are `date | description [(edited)] | hours | source |
//! #trx | author | actions`.

use std::collections::HashSet;

use laravel::numeric::Decimal;

/// One worklog row of the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardRow {
    pub date: String,
    pub description: String,
    pub hours: String,
    pub trx_id: String,
    pub author: String,
    pub edited: bool,
}

/// The rows of one card.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorklogCard {
    pub rows: Vec<CardRow>,
}

/// What a row has to look like to count as a given worklog.
#[derive(Debug, Clone)]
pub struct WantedRow {
    pub date: String,
    pub hours: String,
    pub description: String,
    /// Display names the author cell may carry; empty means the author is not compared.
    pub authors: Vec<String>,
}

/// Result of looking for one specific row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowMatch {
    One(CardRow),
    None,
    Several,
}

/// Parse the card out of a response body; `None` when the body holds no card at all.
pub fn parse_card(html: &str) -> Option<WorklogCard> {
    let start = html.find("id=\"odoo-card\"")?;
    let card = &html[start..];
    let body = &card[card.find("<tbody")?..];
    let body = &body[..body.find("</tbody>").unwrap_or(body.len())];

    let rows = blocks(body, "<tr", "</tr>").into_iter().filter_map(row_of).collect();

    Some(WorklogCard { rows })
}

impl WorklogCard {
    /// Rows that look like `wanted` and whose trx id is not in `claimed`.
    pub fn find_unclaimed(&self, wanted: &WantedRow, claimed: &HashSet<String>) -> RowMatch {
        let mut hits = self
            .rows
            .iter()
            .filter(|row| !claimed.contains(&row.trx_id) && wanted.matches(row));

        match (hits.next(), hits.next()) {
            (Some(row), None) => RowMatch::One(row.clone()),
            (None, _) => RowMatch::None,
            _ => RowMatch::Several,
        }
    }

    /// The row for a trx id, if the card still lists it.
    pub fn row(&self, trx_id: &str) -> Option<&CardRow> {
        self.rows.iter().find(|row| row.trx_id == trx_id)
    }
}

impl WantedRow {
    fn matches(&self, row: &CardRow) -> bool {
        self.shows(row) && self.written_by(row)
    }

    /// Whether the row carries the wanted date, hours and description.
    pub fn shows(&self, row: &CardRow) -> bool {
        row.date == self.date && same_hours(&row.hours, &self.hours) && same_text(&row.description, &self.description)
    }

    fn written_by(&self, row: &CardRow) -> bool {
        self.authors.is_empty() || self.authors.iter().any(|author| same_text(author, &row.author))
    }
}

fn row_of(row: &str) -> Option<CardRow> {
    let cells: Vec<String> = blocks(row, "<td", "</td>").into_iter().map(text_of).collect();
    if cells.len() < 6 {
        return None;
    }

    let trx_id = cells[4].trim_start_matches('#').to_string();
    if trx_id.is_empty() {
        return None;
    }

    let edited = cells[1].contains("(edited)");
    let description = collapse(&cells[1].replace("(edited)", ""));

    Some(CardRow {
        date: cells[0].clone(),
        description,
        hours: hours_text(&cells[2]),
        trx_id,
        author: cells[5].clone(),
        edited,
    })
}

/// The inner parts of every `open … close` element, in order.
fn blocks<'a>(html: &'a str, open: &str, close: &str) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut rest = html;

    while let Some(at) = rest.find(open) {
        let after = &rest[at + open.len()..];
        // `<td` must not swallow `<tdx`, nor `<tr` a `<track`.
        if !after.starts_with(['>', ' ', '\n', '\t']) {
            rest = after;
            continue;
        }
        let Some(start) = after.find('>') else { break };
        let inner = &after[start + 1..];
        let Some(end) = inner.find(close) else { break };

        found.push(&inner[..end]);
        rest = &inner[end + close.len()..];
    }

    found
}

/// Visible text of a fragment: tags dropped, entities decoded, whitespace collapsed.
fn text_of(fragment: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;

    for ch in fragment.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }

    collapse(&decode_entities(&text))
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let decoded = tail
            .find(';')
            .filter(|end| *end <= 8)
            .and_then(|end| entity(&tail[1..end]).map(|ch| (ch, end)));

        match decoded {
            Some((ch, end)) => {
                out.push(ch);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }

    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn same_text(left: &str, right: &str) -> bool {
    collapse(left).to_lowercase() == collapse(right).to_lowercase()
}

fn hours_text(text: &str) -> String {
    text.trim()
        .parse::<Decimal>()
        .map(|hours| hours.normalized().to_string())
        .unwrap_or_else(|_| text.trim().to_string())
}

fn same_hours(left: &str, right: &str) -> bool {
    hours_text(left) == hours_text(right)
}
