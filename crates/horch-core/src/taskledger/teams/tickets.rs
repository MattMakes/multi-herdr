use anyhow::Result;
use rusqlite::Connection;

use super::{Team, MEMBER, MEMBER_NUMBER, TEAMWORK};
use crate::taskledger::loops::like;
use crate::taskledger::tasks::{NewTask, Task, ONE_OFF_TICKET};

pub(in crate::taskledger) fn tickets(
    conn: &Connection,
    placeholder: &Task,
    team: &Team,
) -> Result<Vec<(String, NewTask)>> {
    let ticket = placeholder.ticket_snapshot.as_deref().unwrap_or_default();
    let personas: Vec<&str> = team
        .members
        .iter()
        .flat_map(|member| vec![member.persona.as_str(); *member.count.start()])
        .collect();
    let total = personas.len();
    let model = like(conn, placeholder)?;
    let made = |(at, persona): (usize, &str)| {
        let number = (at + 1).to_string();
        let of_member = |text: &String| text.replace(MEMBER_NUMBER, &number);
        let new = NewTask {
            own: model.own.iter().map(of_member).collect(),
            no_touch: model.no_touch.iter().map(of_member).collect(),
            land_check: model.land_check.as_ref().map(of_member),
            title: format!("{} ({number} of {total})", placeholder.title),
            task_file: ONE_OFF_TICKET.to_string(),
            primary: persona.to_string(),
            ticket_snapshot: Some(ticket_of(ticket, persona, &number)),
            ..model.clone()
        };
        (number, new)
    };
    Ok(personas.into_iter().enumerate().map(made).collect())
}

fn ticket_of(ticket: &str, persona: &str, number: &str) -> String {
    let is_team_field = |line: &str| {
        let line = line.trim().to_lowercase();
        [MEMBER, TEAMWORK]
            .iter()
            .any(|name| line.starts_with(&format!("**{}:**", name.to_lowercase())))
    };
    let mut lines = Vec::new();
    let mut is_in_fields = false;
    for line in ticket.lines() {
        is_in_fields &= !line.trim().is_empty();
        if !(is_in_fields && is_team_field(line)) {
            lines.push(line.replace(MEMBER_NUMBER, number));
        }
        if line.contains("horch-ticket:") && !is_in_fields {
            is_in_fields = true;
            lines.push(format!(
                "**Persona:** primary `{persona}` · **Parallel:** yes"
            ));
        }
    }
    lines.join("\n") + "\n"
}
