use chrono::{DateTime, Days, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::{thread, time::Duration};
use tauri::{AppHandle, Emitter};

const REFRESH: Duration = Duration::from_secs(300);

const LINEAR_QUERY: &str = r#"query {
  viewer {
    assignedIssues(first: 6, orderBy: updatedAt, filter: { state: { type: { nin: ["completed", "canceled"] } } }) {
      nodes { identifier title state { name } }
    }
  }
}"#;

#[derive(Serialize, Clone)]
pub struct Issue {
    id: String,
    title: String,
    state: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CalEvent {
    title: String,
    start: String,
    all_day: bool,
}

#[derive(Serialize, Clone, Default)]
pub struct Agenda {
    issues: Vec<Issue>,
    events: Vec<CalEvent>,
}

static LATEST: Mutex<Option<Agenda>> = Mutex::new(None);

fn linear(key: &str) -> Option<Vec<Issue>> {
    let res: Value = reqwest::blocking::Client::new()
        .post("https://api.linear.app/graphql")
        .header("Authorization", key)
        .json(&json!({ "query": LINEAR_QUERY }))
        .send()
        .ok()?
        .json()
        .ok()?;
    let nodes = res["data"]["viewer"]["assignedIssues"]["nodes"].as_array()?;
    Some(
        nodes
            .iter()
            .map(|n| Issue {
                id: n["identifier"].as_str().unwrap_or_default().into(),
                title: n["title"].as_str().unwrap_or_default().into(),
                state: n["state"]["name"].as_str().unwrap_or_default().into(),
            })
            .collect(),
    )
}

/// ICS wraps long lines; a leading space or tab means "continues the previous line".
fn unfold(ics: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in ics.lines() {
        if raw.starts_with(' ') || raw.starts_with('\t') {
            if let Some(last) = lines.last_mut() {
                last.push_str(&raw[1..]);
            }
        } else {
            lines.push(raw.to_string());
        }
    }
    lines
}

fn parse_start(params: &str, value: &str) -> Option<(DateTime<Local>, bool)> {
    if params.contains("VALUE=DATE") || value.len() == 8 {
        let d = NaiveDate::parse_from_str(value, "%Y%m%d").ok()?;
        return Some((
            Local
                .from_local_datetime(&d.and_hms_opt(0, 0, 0)?)
                .single()?,
            true,
        ));
    }
    if let Some(v) = value.strip_suffix('Z') {
        let n = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
        return Some((Utc.from_utc_datetime(&n).with_timezone(&Local), false));
    }
    let n = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok()?;
    let tz: Option<chrono_tz::Tz> = params
        .split(';')
        .find_map(|p| p.strip_prefix("TZID="))
        .and_then(|t| t.parse().ok());
    let dt = match tz {
        Some(tz) => tz.from_local_datetime(&n).single()?.with_timezone(&Local),
        None => Local.from_local_datetime(&n).single()?,
    };
    Some((dt, false))
}

fn expand(
    block: &[String],
    from: DateTime<Local>,
    to: DateTime<Local>,
) -> Vec<(DateTime<Local>, CalEvent)> {
    let field = |name: &str| {
        block
            .iter()
            .find(|l| l.split([';', ':']).next() == Some(name))
    };

    if field("STATUS").is_some_and(|l| l.ends_with("CANCELLED")) {
        return vec![];
    }
    let Some(start_line) = field("DTSTART") else {
        return vec![];
    };
    let Some((head, value)) = start_line.split_once(':') else {
        return vec![];
    };
    let params = head.split_once(';').map(|(_, p)| p).unwrap_or("");
    let Some((first, all_day)) = parse_start(params, value) else {
        return vec![];
    };
    let title = field("SUMMARY")
        .and_then(|l| l.split_once(':'))
        .map(|(_, v)| v.replace("\\,", ","))
        .unwrap_or_default();

    let starts: Vec<DateTime<Local>> = match field("RRULE") {
        None => vec![first],
        Some(rule) => {
            let mut spec = format!("{start_line}\n{rule}");
            for ex in block.iter().filter(|l| l.starts_with("EXDATE")) {
                spec.push('\n');
                spec.push_str(ex);
            }
            match spec.parse::<rrule::RRuleSet>() {
                Ok(set) => set
                    .after(from.with_timezone(&rrule::Tz::UTC))
                    .before(to.with_timezone(&rrule::Tz::UTC))
                    .all(50)
                    .dates
                    .into_iter()
                    .map(|d| d.with_timezone(&Local))
                    .collect(),
                Err(_) => vec![first],
            }
        }
    };

    starts
        .into_iter()
        .filter(|s| *s >= from && *s < to)
        .map(|s| {
            let event = CalEvent {
                title: title.clone(),
                start: s.to_rfc3339(),
                all_day,
            };
            (s, event)
        })
        .collect()
}

fn calendar(url: &str) -> Option<Vec<CalEvent>> {
    let ics = reqwest::blocking::get(url).ok()?.text().ok()?;
    let today = Local::now().date_naive();
    let from = Local
        .from_local_datetime(&today.and_hms_opt(0, 0, 0)?)
        .single()?;
    let to = from.checked_add_days(Days::new(2))?;

    let mut found: Vec<(DateTime<Local>, CalEvent)> = Vec::new();
    let mut block: Vec<String> = Vec::new();
    let mut inside = false;
    for line in unfold(&ics) {
        match line.as_str() {
            "BEGIN:VEVENT" => {
                inside = true;
                block.clear();
            }
            "END:VEVENT" => {
                inside = false;
                found.extend(expand(&block, from, to));
            }
            _ if inside => block.push(line),
            _ => {}
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.dedup_by(|a, b| a.0 == b.0 && a.1.title == b.1.title);
    Some(found.into_iter().map(|(_, e)| e).take(12).collect())
}

fn refresh() -> Agenda {
    let s = crate::settings::get();
    Agenda {
        issues: s
            .linear_api_key
            .as_deref()
            .and_then(linear)
            .unwrap_or_default(),
        events: s
            .calendar_ics
            .as_deref()
            .and_then(calendar)
            .unwrap_or_default(),
    }
}

fn publish(app: &AppHandle) {
    let agenda = refresh();
    *LATEST.lock().unwrap() = Some(agenda.clone());
    let _ = app.emit("agenda", &agenda);
}

pub fn start(app: AppHandle) {
    thread::spawn(move || {
        loop {
            publish(&app);
            thread::sleep(REFRESH);
        }
    });
}

/// Refresh now instead of waiting for the next round, e.g. after the Linear key changed.
pub fn refresh_now(app: AppHandle) {
    thread::spawn(move || publish(&app));
}

#[tauri::command]
pub fn agenda() -> Option<Agenda> {
    LATEST.lock().unwrap().clone()
}
