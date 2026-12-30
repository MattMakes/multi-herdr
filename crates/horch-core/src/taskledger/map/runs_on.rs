use std::collections::BTreeSet;
use std::fmt;

use super::{field_block, field_name, version_of, TICKET_VERSION};
use crate::roster::Roster;
use crate::routing::runs_on::{choose, start_the_same, RunChoice, ThisComputer};

pub(super) const NAME: &str = "Runs on";

const FORM: &str = "primary harness `<harness>` model `<model>` effort `<effort>`, fallback \
                    model `<model>`; each part is optional, and · **Approved:** `<model>` can follow";

const APPROVED: &str = "**Approved:**";

const NO_FALLBACK: &str = "Runs on has a fallback part, but the ticket has no fallback teammate; \
                           add it to Persona";

const TWICE: &str = "the ticket has 2 lines Runs on; keep 1";

const OUTSIDE: &str =
    "Runs on stands outside the field block, so no worker obeys it; put it directly \
                       below Persona";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunsOn {
    pub primary: RunChoice,
    pub fallback: RunChoice,
}

pub(in crate::taskledger) fn read(text: &str) -> RunsOn {
    line_of(text)
        .and_then(|(_, line)| parse(line).ok())
        .unwrap_or_default()
}

pub(super) fn parse(line: &str) -> Result<RunsOn, String> {
    let value = line.split_once(":**").map_or("", |(_, value)| value);
    parse_value(value).map_err(|why| format!("Runs on: {why}; write {FORM}"))
}

fn parse_value(value: &str) -> Result<RunsOn, String> {
    let (sides, approved) = match value.split_once('·') {
        Some((sides, approved)) => (sides, Some(approved.trim())),
        None => (value, None),
    };
    let mut runs_on = RunsOn::default();
    for side in sides.split(',').map(str::trim) {
        let (name, seat) = side.split_once(' ').unwrap_or((side, ""));
        let choice = match name {
            "primary" => &mut runs_on.primary,
            "fallback" => &mut runs_on.fallback,
            _ => return Err(format!("'{side}' names no side, primary or fallback")),
        };
        if !choice.is_default() {
            return Err(format!("the line has 2 times {name}"));
        }
        *choice = parse_seat(seat).map_err(|why| format!("{name} {why}"))?;
    }
    if let Some(approved) = approved {
        approve(&mut runs_on, approved)?;
    }
    Ok(runs_on)
}

pub(in crate::taskledger) fn parse_seat(text: &str) -> Result<RunChoice, String> {
    let mut choice = RunChoice::default();
    let mut words = text.split_whitespace();
    while let Some(key) = words.next() {
        let is_set = match key {
            "harness" => choice.harness.is_some(),
            "model" => choice.model.is_some(),
            "effort" => choice.effort.is_some(),
            _ => return Err(format!("has '{key}' where harness, model or effort goes")),
        };
        if is_set {
            return Err(format!("has 2 times {key}"));
        }
        let value = unticked(words.next().unwrap_or_default())
            .map_err(|why| format!("has a wrong {key}: {why}"))?;
        match key {
            "harness" => choice.harness = Some(value.parse()?),
            "model" => choice.model = Some(value),
            _ => choice.effort = Some(value),
        }
    }
    if choice.is_default() {
        return Err("has no part harness, model or effort".into());
    }
    Ok(choice)
}

fn approve(runs_on: &mut RunsOn, text: &str) -> Result<(), String> {
    let models = text
        .strip_prefix(APPROVED)
        .ok_or_else(|| format!("'{text}' stands where only {APPROVED} can follow"))?;
    for model in models.split(',') {
        let model = unticked(model.trim())?;
        let mut is_named = false;
        for choice in [&mut runs_on.primary, &mut runs_on.fallback] {
            if choice.model.as_ref() == Some(&model) {
                choice.is_approved = true;
                is_named = true;
            }
        }
        if !is_named {
            return Err(format!("no side has the model {model} that is approved"));
        }
    }
    Ok(())
}

fn unticked(word: &str) -> Result<String, String> {
    word.strip_prefix('`')
        .and_then(|word| word.strip_suffix('`'))
        .filter(|word| !word.is_empty() && !word.contains('`'))
        .map(str::to_string)
        .ok_or_else(|| format!("'{word}' is not a value between backticks"))
}

pub fn problem(
    text: &str,
    primary: &str,
    fallback: Option<&str>,
    roster: &Roster,
    computer: &ThisComputer,
) -> Option<(usize, String)> {
    let (number, line) = readable_line(text)?;
    let runs_on = match line.and_then(parse) {
        Ok(runs_on) => runs_on,
        Err(why) => return Some((number, why)),
    };
    if fallback.is_none() && !runs_on.fallback.is_default() {
        return Some((number, NO_FALLBACK.to_string()));
    }
    let sides = [
        ("primary", Some(primary), &runs_on.primary),
        ("fallback", fallback, &runs_on.fallback),
    ];
    let why = sides
        .into_iter()
        .find_map(|(side, name, choice)| {
            let teammate = roster.get(name?)?;
            let why = choose(roster, teammate, choice, computer).err()?;
            Some(format!("Runs on, {side} {}: {why}", teammate.name))
        })
        .or_else(|| {
            let teammate = roster.get(fallback.filter(|name| *name == primary)?)?;
            let choices = [&runs_on.primary, &runs_on.fallback];
            start_the_same(roster, teammate, choices).then(|| {
                format!(
                    "Runs on: the primary and the fallback {primary} start the same; give 1 of \
                     them another harness, model or effort"
                )
            })
        })?;
    Some((number, why))
}

pub fn is_named(text: &str) -> bool {
    !lines_above_the_body(text).is_empty()
}

fn readable_line(text: &str) -> Option<(usize, Result<&str, String>)> {
    let named = lines_above_the_body(text);
    let &(number, line) = named.first()?;
    if !has_known_version(text) {
        let why = format!(
            "Runs on needs the line <!-- horch-ticket: {TICKET_VERSION} --> directly above the \
             fields"
        );
        return Some((number, Err(why)));
    }
    if let Some((second, _)) = named.get(1) {
        return Some((*second, Err(TWICE.to_string())));
    }
    if line_of(text).is_none() {
        return Some((number, Err(OUTSIDE.to_string())));
    }
    Some((number, Ok(line)))
}

fn lines_above_the_body(text: &str) -> Vec<(usize, &str)> {
    text.lines()
        .map(str::trim)
        .enumerate()
        .take_while(|(_, line)| !line.starts_with("## "))
        .filter(|(_, line)| is_this_field(line))
        .map(|(i, line)| (i + 1, line))
        .collect()
}

fn has_known_version(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    field_block(&lines)
        .is_ok_and(|(start, _)| version_of(lines[start]).as_deref() == Some(TICKET_VERSION))
}

fn is_this_field(line: &str) -> bool {
    field_name(line).is_some_and(|name| name.eq_ignore_ascii_case(NAME))
}

fn line_of(text: &str) -> Option<(usize, &str)> {
    if !has_known_version(text) {
        return None;
    }
    let lines: Vec<&str> = text.lines().collect();
    let (_, block) = field_block(&lines).ok()?;
    block
        .into_iter()
        .map(|i| (i + 1, lines[i].trim()))
        .find(|(_, line)| is_this_field(line))
}

impl fmt::Display for RunsOn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sides = [("primary", &self.primary), ("fallback", &self.fallback)];
        let named: Vec<String> = sides
            .iter()
            .filter(|(_, choice)| !choice.is_default())
            .map(|(side, choice)| format!("{side}{}", seat_text(choice)))
            .collect();
        let approved: BTreeSet<String> = sides
            .iter()
            .filter(|(_, choice)| choice.is_approved)
            .filter_map(|(_, choice)| choice.model.as_ref())
            .map(|model| format!("`{model}`"))
            .collect();
        write!(f, "**{NAME}:** {}", named.join(", "))?;
        if approved.is_empty() {
            return Ok(());
        }
        let approved: Vec<String> = approved.into_iter().collect();
        write!(f, " · {APPROVED} {}", approved.join(", "))
    }
}

fn seat_text(choice: &RunChoice) -> String {
    [
        ("harness", choice.harness.map(|harness| harness.to_string())),
        ("model", choice.model.clone()),
        ("effort", choice.effort.clone()),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some(format!(" {key} `{}`", value?)))
    .collect()
}

#[cfg(test)]
mod tests;
