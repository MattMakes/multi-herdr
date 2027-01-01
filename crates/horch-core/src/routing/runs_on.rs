use std::collections::BTreeSet;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::harness::codex::listed_models;
use crate::harness::{HarnessKind, SkillExposure};
use crate::roster::models::resolve_codex_model;
use crate::roster::{effort_problem, reserved_tier, HorchAccess, ModelSource, Roster, Teammate};
use crate::routing::decision::merge;
use crate::routing::eligible::trains_on_input;
use crate::routing::quota::{pool_for, QuotaView, POOL_GOOGLE, POOL_UNKNOWN};
use crate::runtime::{process, RuntimeContext};
use crate::usage::{builtin_prices, canonical_model};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunChoice {
    pub harness: Option<HarnessKind>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub is_approved: bool,
}

impl RunChoice {
    pub fn is_default(&self) -> bool {
        self.harness.is_none() && self.model.is_none() && self.effort.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computer {
    pub installed: Vec<HarnessKind>,
    pub listed: Vec<(HarnessKind, String)>,
    pub unlisted: Vec<(HarnessKind, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HarnessOption {
    pub harness: HarnessKind,
    pub problem: Option<String>,
    pub models: Vec<ModelOption>,
    pub unlisted: Option<String>,
    pub falls_away: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelOption {
    pub model: String,
    pub efforts: Vec<String>,
    pub needs_approval: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locality: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub teammate: Teammate,
    pub seat: Option<String>,
    pub falls_away: Vec<String>,
}

pub fn options(roster: &Roster, teammate: &Teammate, computer: &Computer) -> Vec<HarnessOption> {
    HarnessKind::ALL
        .iter()
        .copied()
        .filter(|harness| *harness != HarnessKind::None)
        .map(|harness| HarnessOption {
            harness,
            problem: harness_problem(roster, teammate, harness, computer),
            models: models_of(roster, harness, computer),
            unlisted: computer
                .unlisted
                .iter()
                .find(|(of, _)| *of == harness)
                .map(|(_, why)| why.clone()),
            falls_away: seat_on(roster, teammate, harness)
                .map(|seat| falls_away(roster, teammate, &onto_seat(teammate, seat)))
                .unwrap_or_default(),
        })
        .collect()
}

pub fn choose(
    roster: &Roster,
    teammate: &Teammate,
    choice: &RunChoice,
    computer: &Computer,
) -> Result<Chosen, String> {
    if !choice.is_default() {
        check(roster, teammate, choice, computer)?;
    }
    Ok(carry(roster, teammate, choice))
}

pub fn carry(roster: &Roster, teammate: &Teammate, choice: &RunChoice) -> Chosen {
    let harness = choice.harness.unwrap_or(teammate.agent);
    let seat = seat_on(roster, teammate, harness);
    let mut carried = seat.map_or_else(|| teammate.clone(), |seat| onto_seat(teammate, seat));
    if choice.model.is_some() {
        carried.model = choice.model.clone();
    }
    carried.effort = choice
        .effort
        .clone()
        .or_else(|| default_effort(&carried, seat));
    if !choice.is_default() {
        carried.fallbacks.clear();
    }
    Chosen {
        falls_away: seat
            .map(|_| falls_away(roster, teammate, &carried))
            .unwrap_or_default(),
        seat: seat.map(|seat| seat.name.clone()),
        teammate: carried,
    }
}

pub(crate) fn start_the_same(
    roster: &Roster,
    teammate: &Teammate,
    choices: [&RunChoice; 2],
) -> bool {
    let prices = builtin_prices();
    let [first, second] = choices.map(|choice| {
        let carried = carry(roster, teammate, choice).teammate;
        let model = carried
            .model
            .map(|model| resolved_model(carried.agent, &model, roster))
            .map(|model| canonical_model(&prices, &model));
        (carried.agent, model, carried.effort)
    });
    first == second
}

pub(crate) fn resolved_model(agent: HarnessKind, model: &str, roster: &Roster) -> String {
    if agent != HarnessKind::Codex {
        return model.to_string();
    }
    roster
        .teammates
        .values()
        .filter(|t| t.agent == agent && roster.model_alias(&t.name) == Some(model))
        .find_map(|t| t.model.clone())
        .unwrap_or_else(|| resolve_codex_model(model, Err("no teammate names the family")))
}

pub(crate) fn onto_seat(teammate: &Teammate, seat: &Teammate) -> Teammate {
    Teammate {
        skills_when: teammate.skills_when.clone(),
        skill_links: teammate.skill_links.clone(),
        ..merge(teammate, seat)
    }
}

const NO_READING: &str = "no quota reading has them; run horch quota --refresh";

pub type ThisComputer = LazyLock<Computer, Box<dyn FnOnce() -> Computer + Send>>;

impl Computer {
    pub fn with_every_harness() -> ThisComputer {
        ThisComputer::new(Box::new(|| Computer {
            installed: HarnessKind::ALL.to_vec(),
            listed: Vec::new(),
            unlisted: Vec::new(),
        }))
    }

    pub fn read(ctx: &RuntimeContext, view: Option<&QuotaView>) -> Computer {
        let installed = HarnessKind::ALL
            .iter()
            .copied()
            .filter(|harness| {
                harness
                    .binary(&ctx.bins.harness)
                    .is_some_and(|bin| process::resolve(ctx, &bin).is_some())
            })
            .collect::<Vec<_>>();
        let mut unlisted = Vec::new();
        let mut codex = Vec::new();
        if installed.contains(&HarnessKind::Codex) {
            match listed_models(&ctx.bins.harness.codex) {
                Ok(models) => codex = models,
                Err(e) => unlisted.push((HarnessKind::Codex, format!("{e:#}"))),
            }
        }
        let has_antigravity = installed.contains(&HarnessKind::Antigravity);
        if has_antigravity && models_in(view, POOL_GOOGLE).is_none() {
            unlisted.push((HarnessKind::Antigravity, NO_READING.to_string()));
        }
        let mut pi_models = Vec::new();
        if installed.contains(&HarnessKind::Pi) {
            match crate::harness::pi::list_models(ctx) {
                Ok(models) => pi_models = models,
                Err(why) => unlisted.push((HarnessKind::Pi, why)),
            }
        }
        let listed = codex
            .into_iter()
            .map(|model| (HarnessKind::Codex, model))
            .chain(pool_models(view, POOL_GOOGLE, HarnessKind::Antigravity, ""))
            .chain(pi_models.into_iter().map(|model| (HarnessKind::Pi, model)))
            .collect();
        Computer {
            installed,
            listed,
            unlisted,
        }
    }
}

fn models_in<'v>(view: Option<&'v QuotaView>, pool: &str) -> Option<&'v [String]> {
    view?.file.pools.get(pool)?.models.as_deref()
}

fn pool_models(
    view: Option<&QuotaView>,
    pool: &str,
    harness: HarnessKind,
    prefix: &str,
) -> Vec<(HarnessKind, String)> {
    models_in(view, pool)
        .unwrap_or_default()
        .iter()
        .map(|model| model.strip_suffix(":latest").unwrap_or(model))
        .map(|model| (harness, format!("{prefix}{model}")))
        .collect()
}

fn check(
    roster: &Roster,
    teammate: &Teammate,
    choice: &RunChoice,
    computer: &Computer,
) -> Result<(), String> {
    let who = &teammate.name;
    let harness = choice.harness.unwrap_or(teammate.agent);
    let options = options(roster, teammate, computer);
    let option = options
        .iter()
        .find(|option| option.harness == harness)
        .ok_or_else(|| format!("{who} cannot run on harness {harness}; choose another harness"))?;
    if let Some(problem) = &option.problem {
        return Err(problem.clone());
    }
    if choice.model.is_none() && harness != teammate.agent {
        return Err(format!(
            "{who} runs on {}, so the harness {harness} needs a model; choose 1 of: {}",
            teammate.agent,
            names(&option.models)
        ));
    }
    if let Some(model) = &choice.model {
        check_model(teammate, option, model, choice.is_approved)?;
    }
    check_effort(
        harness,
        &carry(roster, teammate, choice).teammate,
        choice.effort.as_deref(),
    )
}

fn check_model(
    teammate: &Teammate,
    option: &HarnessOption,
    model: &str,
    is_approved: bool,
) -> Result<(), String> {
    let harness = option.harness;
    let Some(known) = option.models.iter().find(|known| known.model == model) else {
        let names = names(&option.models);
        return Err(match &option.unlisted {
            Some(why) => format!(
                "{harness} did not list its models ({why}), so horch cannot tell whether it has \
                 '{model}'; try again, or choose 1 of: {names}"
            ),
            None => {
                format!("{harness} has no model '{model}' that horch knows; choose 1 of: {names}")
            }
        });
    };
    Roster::model_is_spawnable(model, &teammate.name, ModelSource::Operator)
        .map_err(|e| format!("{e:#}"))?;
    let is_new = teammate.agent != harness || teammate.model.as_deref() != Some(model);
    match known
        .needs_approval
        .as_ref()
        .filter(|_| is_new && !is_approved)
    {
        Some(why) => Err(format!(
            "{why}, so it needs the approval of the operator; choose another model, or ask the \
             operator to approve {model}"
        )),
        None => Ok(()),
    }
}

fn check_effort(
    harness: HarnessKind,
    carried: &Teammate,
    effort: Option<&str>,
) -> Result<(), String> {
    let model = carried.model.as_deref();
    let Some(problem) = effort.and_then(|effort| effort_problem(harness, model, effort)) else {
        return Ok(());
    };
    let valid = efforts(harness, model.unwrap_or_default());
    let repair = if valid.is_empty() {
        "remove the effort".to_string()
    } else {
        format!("choose 1 of: {}", valid.join(", "))
    };
    Err(format!("{problem}; {repair}"))
}

fn names(models: &[ModelOption]) -> String {
    models
        .iter()
        .map(|option| option.model.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn harness_problem(
    roster: &Roster,
    teammate: &Teammate,
    harness: HarnessKind,
    computer: &Computer,
) -> Option<String> {
    let who = &teammate.name;
    if !computer.installed.contains(&harness) {
        return Some(format!(
            "{harness} is not on this computer; install it, or choose another harness"
        ));
    }
    if harness == teammate.agent {
        return None;
    }
    if let Some(limit) = safety_limit(teammate) {
        return Some(format!(
            "{who} has the safety limit {limit}, which only {} keeps; leave the harness of {who} \
             as it is, or choose another teammate",
            teammate.agent
        ));
    }
    seat_on(roster, teammate, harness).is_none().then(|| {
        format!(
            "no generic teammate runs on {harness}, so horch has no permissions for {who} there; \
             choose another harness"
        )
    })
}

fn safety_limit(teammate: &Teammate) -> Option<&'static str> {
    [
        ("sandbox", teammate.sandbox.is_some()),
        ("spawn_only", !teammate.spawn_only.is_empty()),
        (
            "horch_access: report",
            teammate.horch_access == HorchAccess::Report,
        ),
    ]
    .into_iter()
    .find_map(|(limit, is_set)| is_set.then_some(limit))
}

fn seat_on<'r>(
    roster: &'r Roster,
    teammate: &Teammate,
    harness: HarnessKind,
) -> Option<&'r Teammate> {
    if harness == teammate.agent {
        return None;
    }
    let is_first_choice = |seat: &Teammate| teammate.fallbacks.contains(&seat.name);
    roster
        .teammates
        .values()
        .filter(|seat| seat.agent == harness && seat.generic && seat.offered)
        .min_by_key(|seat| {
            (
                !is_first_choice(seat),
                seat.permission_mode != teammate.permission_mode,
                &seat.name,
            )
        })
}

fn default_effort(carried: &Teammate, seat: Option<&Teammate>) -> Option<String> {
    let takes =
        |effort: &String| effort_problem(carried.agent, carried.model.as_deref(), effort).is_none();
    carried
        .effort
        .clone()
        .filter(takes)
        .or_else(|| seat?.effort.clone().filter(takes))
}

fn models_of(roster: &Roster, harness: HarnessKind, computer: &Computer) -> Vec<ModelOption> {
    let seats = roster.teammates.values().filter(|t| t.agent == harness);
    let in_use = seats.clone().filter_map(|t| t.model.clone());
    let aliases = seats
        .clone()
        .filter_map(|t| roster.model_alias(&t.name).map(str::to_string));
    let listed = computer
        .listed
        .iter()
        .filter(|(of, _)| *of == harness)
        .map(|(_, model)| model.clone());
    let models: BTreeSet<String> = in_use
        .chain(aliases)
        .chain(listed)
        .chain(priced_models(harness))
        .collect();
    models
        .into_iter()
        .map(|model| ModelOption {
            efforts: efforts(harness, &model),
            needs_approval: needs_approval(roster, harness, &model),
            locality: harness
                .adapter()
                .model_locality_for_home(roster.home.as_deref(), &model)
                .map(str::to_string),
            model,
        })
        .collect()
}

fn priced_models(harness: HarnessKind) -> Vec<String> {
    let Some(prefix) = harness.price_table_prefix() else {
        return Vec::new();
    };
    builtin_prices()
        .into_keys()
        .filter(|model| model.starts_with(prefix))
        .collect()
}

fn efforts(harness: HarnessKind, model: &str) -> Vec<String> {
    harness
        .capabilities()
        .effort
        .iter()
        .filter(|effort| effort_problem(harness, Some(model), effort).is_none())
        .map(|effort| effort.to_string())
        .collect()
}

fn needs_approval(roster: &Roster, harness: HarnessKind, model: &str) -> Option<String> {
    let trains = harness == HarnessKind::OpenCode
        || roster
            .teammates
            .values()
            .any(|t| t.agent == harness && t.model.as_deref() == Some(model) && trains_on_input(t));
    if let Some((tier, _)) = reserved_tier(model) {
        return Some(format!("{model} is of the reserved tier {tier}"));
    }
    if let Some(costs_money) = harness
        .adapter()
        .model_costs_money(roster.home.as_deref(), model)
    {
        if costs_money {
            return Some(format!(
                "{model} on {harness} can cost money outside your subscription"
            ));
        }
        return trains.then(|| format!("{model} on {harness} trains on its input"));
    }
    if pool_for(harness.as_str(), model) == POOL_UNKNOWN {
        return Some(format!(
            "{model} on {harness} can cost money outside your subscription"
        ));
    }
    trains.then(|| format!("{model} on {harness} trains on its input"))
}

fn falls_away(roster: &Roster, original: &Teammate, carried: &Teammate) -> Vec<String> {
    let caps = carried.agent.capabilities();
    let servers = original
        .mcp_servers
        .iter()
        .flat_map(|servers| servers.keys());
    let servers = servers.chain(&original.mcp_config_files).cloned();
    let plugins = original
        .plugin_dirs
        .iter()
        .chain(original.plugin_skills.keys());
    let variables = original
        .env
        .keys()
        .filter(|name| !carried.env.contains_key(*name));
    let loses_hooks = !caps.native_hooks && !roster.merged_hooks(original).is_empty();
    let loses_skills = caps.skill_exposure == SkillExposure::None && !original.skills.is_empty();
    let prompt = original.system_prompt.iter();
    let prompt = prompt.filter(|_| carried.system_prompt.is_none());
    let mut lost: Vec<String> = Vec::new();
    lost.extend(named("the MCP server", servers));
    lost.extend(lost_permissions(original, carried));
    lost.extend(loses_hooks.then(|| "the hooks of this teammate".to_string()));
    lost.extend(loses_skills.then(|| "the skill files of this teammate".to_string()));
    lost.extend(named("the plugin", plugins.cloned()));
    lost.extend(named("the settings file", original.settings.clone()));
    lost.extend(named("the environment variable", variables.cloned()));
    lost.extend(named("the system prompt", prompt.cloned()));
    lost
}

fn lost_permissions(original: &Teammate, carried: &Teammate) -> Vec<String> {
    let denied = match original.disallowed_tools.is_empty() {
        true => format!("the use of {}", carried.disallowed_tools.join(", ")),
        false => format!("the block on {}", original.disallowed_tools.join(", ")),
    };
    [
        (
            "its own list of tools".to_string(),
            original.tools != carried.tools,
        ),
        (
            denied,
            original.disallowed_tools != carried.disallowed_tools,
        ),
        (
            "its list of tools that need no question".to_string(),
            original.allowed_tools != carried.allowed_tools,
        ),
        (
            "its permission mode".to_string(),
            original.permission_mode != carried.permission_mode,
        ),
    ]
    .into_iter()
    .filter_map(|(what, is_lost)| is_lost.then_some(what))
    .collect()
}

fn named(what: &str, names: impl IntoIterator<Item = String>) -> Option<String> {
    let names: Vec<String> = names.into_iter().collect();
    let plural = if names.len() == 1 { "" } else { "s" };
    (!names.is_empty()).then(|| format!("{what}{plural} {}", names.join(", ")))
}

#[cfg(test)]
mod tests;
