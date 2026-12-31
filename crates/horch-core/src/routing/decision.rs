use crate::clock::civil::TimeDelta;
use serde::{Deserialize, Serialize};

use crate::harness::HarnessKind;
use crate::ids::{IdError, TeammateName};
use crate::roster::{effort_problem, Roster, Teammate};
use crate::routing::eligible::eligible_fallbacks;
use crate::routing::policy::BalanceMode;
use crate::routing::quota::{self, Assessment, ModelCheck, QuotaView, State};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GateFlags {
    pub exact: bool,
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PoolLine {
    pub pool: String,
    pub state: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "decision", rename_all = "lowercase")]
pub enum Decision {
    Spawn {
        teammate: String,
        note: Option<String>,
    },
    Substitute {
        original: String,
        via: String,
        reason: String,
    },
    Refuse {
        teammate: String,
        reason: String,
        pools: Vec<PoolLine>,
    },
}

impl Decision {
    pub fn line(&self) -> Option<String> {
        match self {
            Decision::Spawn { note, .. } => note.as_ref().map(|n| format!("NOTE: {n}")),
            Decision::Substitute {
                original,
                via,
                reason,
            } => Some(format!(
                "SUBSTITUTED: {original} runs on {via}. Reason: {reason}."
            )),
            Decision::Refuse {
                teammate, pools, ..
            } => {
                let pools: Vec<String> = pools
                    .iter()
                    .map(|p| format!("{} {} ({}).", p.pool, p.state, p.detail))
                    .collect();
                Some(format!(
                    "REFUSED: {teammate} cannot start. {} Options: wait, --force, or choose a teammate yourself.",
                    pools.join(" ")
                ))
            }
        }
    }
}

pub fn merge(original: &Teammate, fallback: &Teammate) -> Teammate {
    let mut m = fallback.clone();
    m.name = original.name.clone();
    m.brief_description = original.brief_description.clone();
    m.base = original.base.clone();
    m.persona = original.persona.clone();
    m.phase = original.phase;
    m.skills = original.skills.clone();
    m.available_skills = original.available_skills.clone();
    m.operator_skills = original.operator_skills.clone();
    m.generic = original.generic;
    m.offered = original.offered;
    m.first_instruction = original.first_instruction.clone();
    if fallback.agent == HarnessKind::Claude {
        m.system_prompt = original.system_prompt.clone();
        m.system_prompt_text = original.system_prompt_text.clone();
    } else {
        m.system_prompt = None;
        m.system_prompt_text = None;
    }
    m.fallbacks = original.fallbacks.clone();
    m.categories = original.categories.clone();
    m.hooks = original.hooks.clone();
    m.effort = match &original.effort {
        Some(e) if effort_problem(fallback.agent, fallback.model.as_deref(), e).is_none() => {
            Some(e.clone())
        }
        _ => fallback.effort.clone(),
    };
    m
}

pub fn summary(a: &Assessment, view: &QuotaView) -> String {
    match &a.worst {
        Some(w) if a.state != State::Exhausted || a.reason.contains('%') => {
            let pace = w
                .pace(view.now)
                .filter(|p| a.state == State::Tight && *p > view.policy.pace_factor)
                .map(|p| format!(", pace {p:.1}x"))
                .unwrap_or_default();
            let resets = w
                .resets_at
                .as_ref()
                .map(|r| format!(", resets {}", quota::short_time(r)))
                .unwrap_or_default();
            format!("{} {}{pace}{resets}", w.label(), w.shown_pct(view.now))
        }
        _ => a.reason.clone(),
    }
}

fn reason_line(a: &Assessment, view: &QuotaView) -> String {
    match &a.worst {
        Some(w) if a.state != State::Unknown && a.reason.contains('%') => {
            let mut s = format!("{} {} {}", a.pool, w.label(), w.shown_pct(view.now));
            if let Some(r) = w.resets_at.as_deref().and_then(crate::clock::parse) {
                let r = r + TimeDelta::seconds(30);
                s.push_str(&format!(", resets {}", r.format("%Y-%m-%dT%H:%MZ")));
            }
            s
        }
        _ => format!("{} {}: {}", a.pool, a.state, a.reason),
    }
}

struct Candidate {
    name: String,
    state: State,
    assessment: Assessment,
}

fn candidates(req: &Teammate, roster: &Roster, view: &QuotaView) -> Vec<Candidate> {
    eligible_fallbacks(req, roster, view)
        .into_iter()
        .filter(|e| e.fallback_index.is_some() && e.is_eligible())
        .map(|e| {
            let model = e.model.as_ref().map(|m| m.as_str()).unwrap_or_default();
            let a = view.assess(e.harness.as_str(), model);
            Candidate {
                name: e.teammate.to_string(),
                state: a.state,
                assessment: a,
            }
        })
        .collect()
}

fn pool_line(a: &Assessment, view: &QuotaView) -> PoolLine {
    PoolLine {
        pool: a.pool.clone(),
        state: a.state.to_string(),
        detail: summary(a, view),
    }
}

struct Gate<'a> {
    req: &'a Teammate,
    view: &'a QuotaView,
    a: Assessment,
    cands: Vec<Candidate>,
}

impl Gate<'_> {
    fn spawn(&self, note: Option<String>) -> Decision {
        Decision::Spawn {
            teammate: self.req.name.clone(),
            note,
        }
    }

    fn pool_note(&self, extra: Option<&Candidate>) -> String {
        let a = &self.a;
        let mut n = format!("{} pool {} ({}).", a.pool, a.state, summary(a, self.view));
        if let Some(c) = extra {
            n.push_str(&format!(" Fallback {} is {}.", c.name, c.state));
        }
        n
    }

    fn substitute(&self, c: &Candidate) -> Decision {
        Decision::Substitute {
            original: self.req.name.clone(),
            via: c.name.clone(),
            reason: reason_line(&self.a, self.view),
        }
    }

    fn refuse(&self) -> Decision {
        let mut pools = vec![pool_line(&self.a, self.view)];
        for c in &self.cands {
            if !pools.iter().any(|p| p.pool == c.assessment.pool) {
                pools.push(pool_line(&c.assessment, self.view));
            }
        }
        Decision::Refuse {
            teammate: self.req.name.clone(),
            reason: reason_line(&self.a, self.view),
            pools,
        }
    }

    fn refuse_or_force(&self, flags: GateFlags) -> Decision {
        if flags.force {
            self.spawn(Some(format!(
                "{} Spawned anyway (--force).",
                self.pool_note(None)
            )))
        } else {
            self.refuse()
        }
    }

    fn tight(&self, flags: GateFlags, first_ok: Option<&Candidate>) -> Decision {
        match first_ok {
            None => self.spawn(Some(self.pool_note(None))),
            Some(c) => {
                let theirs = c.assessment.headroom_per_h.unwrap_or(0.0);
                let ours = self.a.headroom_per_h.unwrap_or(0.0);
                if theirs >= self.view.policy.headroom_ratio * ours && !flags.exact {
                    self.substitute(c)
                } else {
                    self.spawn(Some(self.pool_note(Some(c))))
                }
            }
        }
    }

    fn depleted(&self, flags: GateFlags) -> Decision {
        let usable = self
            .cands
            .iter()
            .find(|c| matches!(c.state, State::Ok | State::Tight));
        match usable {
            Some(c) if !flags.exact => self.substitute(c),
            _ => self.refuse_or_force(flags),
        }
    }

    fn unknown(&self, flags: GateFlags, first_ok: Option<&Candidate>) -> Decision {
        match first_ok {
            Some(c) if !flags.exact => self.substitute(c),
            c => self.spawn(Some(self.pool_note(c))),
        }
    }

    fn by_state(&self, flags: GateFlags, first_ok: Option<&Candidate>) -> Decision {
        match self.a.state {
            State::Ok => self.spawn(None),
            State::Tight => self.tight(flags, first_ok),
            State::Exhausted | State::Broken | State::Cooling => self.depleted(flags),
            State::Unknown => self.unknown(flags, first_ok),
        }
    }

    fn route(&self, mode: BalanceMode, flags: GateFlags) -> Decision {
        let first_ok = self.cands.iter().find(|c| c.state == State::Ok);
        if mode == BalanceMode::Advise {
            let hint = first_ok.or_else(|| self.cands.iter().find(|c| c.state == State::Tight));
            self.spawn(Some(self.pool_note(hint)))
        } else {
            self.by_state(flags, first_ok)
        }
    }
}

pub fn decide(
    req: &Teammate,
    roster: &Roster,
    view: &QuotaView,
    mode: BalanceMode,
    flags: GateFlags,
) -> Decision {
    let model = req.model.as_deref().unwrap_or_default();
    match view.model_check(req.agent.as_str(), model) {
        Some(ModelCheck::Unknown) => unlisted_model(req, roster, view, model).route(mode, flags),
        Some(ModelCheck::Unchecked) => with_note(
            decide_by_quota(req, roster, view, mode, flags),
            format!("horch has no list from agy models, so it did not check the model {model}."),
        ),
        _ => decide_by_quota(req, roster, view, mode, flags),
    }
}

fn unlisted_model<'a>(
    req: &'a Teammate,
    roster: &Roster,
    view: &'a QuotaView,
    model: &str,
) -> Gate<'a> {
    let reason = format!("agy has no model {model}: agy models does not list it");
    let a = view.assess(req.agent.as_str(), model);
    Gate {
        req,
        view,
        a: Assessment {
            state: State::Broken,
            reason,
            headroom_per_h: None,
            worst: None,
            ..a
        },
        cands: candidates(req, roster, view),
    }
}

fn with_note(decision: Decision, extra: String) -> Decision {
    match decision {
        Decision::Spawn { teammate, note } => Decision::Spawn {
            teammate,
            note: Some(match note {
                Some(n) => format!("{n} {extra}"),
                None => extra,
            }),
        },
        other => other,
    }
}

fn decide_by_quota(
    req: &Teammate,
    roster: &Roster,
    view: &QuotaView,
    mode: BalanceMode,
    flags: GateFlags,
) -> Decision {
    let assessed = (mode != BalanceMode::Off)
        .then(|| view.assess(req.agent.as_str(), req.model.as_deref().unwrap_or_default()))
        .filter(|a| a.state != State::Ok);
    match assessed {
        Some(a) => Gate {
            req,
            view,
            a,
            cands: candidates(req, roster, view),
        }
        .route(mode, flags),
        None => Decision::Spawn {
            teammate: req.name.clone(),
            note: None,
        },
    }
}

pub fn resolve(req: &Teammate, roster: &Roster, decision: &Decision) -> Option<Teammate> {
    match decision {
        Decision::Spawn { .. } => Some(req.clone()),
        Decision::Substitute { via, .. } => roster.get(via).map(|f| merge(req, f)),
        Decision::Refuse { .. } => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingMode {
    Auto,
    Advise,
    Off,
    Exact,
    Force,
    Pinned,
    Resume,
    Ungated,
}

impl RoutingMode {
    pub fn for_gate(mode: BalanceMode, flags: GateFlags) -> RoutingMode {
        match mode {
            BalanceMode::Off => RoutingMode::Off,
            BalanceMode::Advise => RoutingMode::Advise,
            BalanceMode::Auto if flags.exact => RoutingMode::Exact,
            BalanceMode::Auto if flags.force => RoutingMode::Force,
            BalanceMode::Auto => RoutingMode::Auto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutingProvenance {
    pub requested: TeammateName,
    pub resolved: TeammateName,
    pub fallback_index: Option<u32>,
    pub pool: String,
    pub pool_state: State,
    pub reason: Option<String>,
    pub mode: RoutingMode,
}

fn fallback_index(req: &Teammate, name: &str) -> Option<u32> {
    req.fallbacks
        .iter()
        .position(|f| f == name)
        .map(|i| i as u32)
}

fn launch_of<'a>(
    req: &'a Teammate,
    roster: &'a Roster,
    decision: &Decision,
) -> Option<(&'a Teammate, Option<u32>)> {
    match decision {
        Decision::Spawn { .. } => Some((req, None)),
        Decision::Substitute { via, .. } => roster.get(via).map(|f| (f, fallback_index(req, via))),
        Decision::Refuse { .. } => None,
    }
}

impl RoutingProvenance {
    pub fn from_decision(
        req: &Teammate,
        roster: &Roster,
        view: &QuotaView,
        decision: &Decision,
        mode: RoutingMode,
    ) -> Result<Option<RoutingProvenance>, IdError> {
        let Some((launch, fallback_index)) = launch_of(req, roster, decision) else {
            return Ok(None);
        };
        let reason = match decision {
            Decision::Spawn { note, .. } => note.clone(),
            Decision::Substitute { reason, .. } => Some(reason.clone()),
            Decision::Refuse { .. } => None,
        };
        let a = view.assess(
            launch.agent.as_str(),
            launch.model.as_deref().unwrap_or_default(),
        );
        Ok(Some(RoutingProvenance {
            requested: TeammateName::new(req.name.as_str())?,
            resolved: TeammateName::new(launch.name.as_str())?,
            fallback_index,
            pool: a.pool,
            pool_state: a.state,
            reason,
            mode,
        }))
    }

    pub fn ungated(req: &Teammate) -> Result<RoutingProvenance, IdError> {
        let name = TeammateName::new(req.name.as_str())?;
        Ok(RoutingProvenance {
            requested: name.clone(),
            resolved: name,
            fallback_index: None,
            pool: quota::pool_for(req.agent.as_str(), req.model.as_deref().unwrap_or_default())
                .to_string(),
            pool_state: State::Unknown,
            reason: None,
            mode: RoutingMode::Ungated,
        })
    }

    pub fn legacy(
        tier: &str,
        via: Option<&str>,
        agent: &str,
        model: &str,
        reason: Option<&str>,
        req: Option<&Teammate>,
    ) -> Result<RoutingProvenance, IdError> {
        Ok(RoutingProvenance {
            requested: TeammateName::new(tier)?,
            resolved: TeammateName::new(via.unwrap_or(tier))?,
            fallback_index: via.zip(req).and_then(|(v, r)| fallback_index(r, v)),
            pool: quota::pool_for(agent, model).to_string(),
            pool_state: State::Unknown,
            reason: reason.map(str::to_owned),
            mode: RoutingMode::Off,
        })
    }

    pub fn resumed(self) -> RoutingProvenance {
        RoutingProvenance {
            mode: RoutingMode::Resume,
            ..self
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RoutingDecision {
    Spawn {
        teammate: String,
    },
    Substitute {
        requested: String,
        resolved: String,
        reason: String,
    },
    Refuse {
        requested: String,
        reason: String,
        pools: Vec<PoolLine>,
    },
}

impl From<&Decision> for RoutingDecision {
    fn from(d: &Decision) -> RoutingDecision {
        match d {
            Decision::Spawn { teammate, .. } => RoutingDecision::Spawn {
                teammate: teammate.clone(),
            },
            Decision::Substitute {
                original,
                via,
                reason,
            } => RoutingDecision::Substitute {
                requested: original.clone(),
                resolved: via.clone(),
                reason: reason.clone(),
            },
            Decision::Refuse {
                teammate,
                reason,
                pools,
            } => RoutingDecision::Refuse {
                requested: teammate.clone(),
                reason: reason.clone(),
                pools: pools.clone(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routing::eligible::trains_on_input;
    use crate::routing::policy::Policy;
    use crate::routing::quota::QuotaFile;

    fn old_candidates(req: &Teammate, roster: &Roster, view: &QuotaView) -> Vec<Candidate> {
        req.fallbacks
            .iter()
            .filter_map(|name| roster.get(name))
            .filter(|f| f.offered && Roster::is_routable(f).is_ok() && !trains_on_input(f))
            .map(|f| {
                let a = view.assess(f.agent.as_str(), f.model.as_deref().unwrap_or_default());
                Candidate {
                    name: f.name.clone(),
                    state: a.state,
                    assessment: a,
                }
            })
            .collect()
    }

    fn summary_of(c: &[Candidate]) -> Vec<(String, State, Assessment)> {
        c.iter()
            .map(|c| (c.name.clone(), c.state, c.assessment.clone()))
            .collect()
    }

    #[test]
    fn arc_13_candidates_equivalent() {
        let mut roster = Roster::builtin().unwrap();
        let mut reserved = roster.require("codex-sol").unwrap().clone();
        reserved.name = "astra-worker".into();
        reserved.model = Some("gpt-6-astra".into());
        roster.insert_for_test(reserved);
        let names: Vec<String> = roster.names().into_iter().map(str::to_owned).collect();
        let mixed: Vec<String> = [
            "ghost",
            "codex-sol",
            "smoke",
            "astra-worker",
            "opencode-pickle",
            "sonnet",
            "codex-terra",
        ]
        .map(String::from)
        .to_vec();
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/telemetry/quota");
        let mut fixtures = 0;
        let mut compared = 0;
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let view = QuotaView::new(
                QuotaFile::read(&entry.path()).unwrap(),
                crate::clock::parse("2026-09-28T18:00:00Z").unwrap(),
                Policy::default(),
                true,
            );
            fixtures += 1;
            for name in &names {
                let t = roster.require(name).unwrap().clone();
                let mut m = t.clone();
                m.fallbacks = mixed.clone();
                for req in [t, m] {
                    assert_eq!(
                        summary_of(&candidates(&req, &roster, &view)),
                        summary_of(&old_candidates(&req, &roster, &view)),
                        "{name} on {}",
                        entry.path().display()
                    );
                    compared += 1;
                }
            }
        }
        assert_eq!(fixtures, 12);
        assert!(compared >= 12 * 33 * 2);
    }
}

#[cfg(test)]
mod bal_tables {
    use super::{decide, merge, Decision, GateFlags};
    use crate::harness::HarnessKind;
    use crate::roster::teammate::testing::every_field;
    use crate::roster::validation::{fallback_problems, fallback_warnings, names_tool};
    use crate::roster::{Roster, Teammate};
    use crate::routing::eligible::trains_on_input;
    use crate::routing::policy::{BalanceMode, Policy};
    use crate::routing::quota::{QuotaFile, QuotaView};

    fn roster() -> Roster {
        Roster::builtin().unwrap()
    }

    fn view(name: &str) -> QuotaView {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/telemetry/quota")
            .join(format!("{name}.json"));
        QuotaView::new(
            QuotaFile::read(&path).unwrap(),
            crate::clock::parse("2026-09-28T18:00:00Z").unwrap(),
            Policy::default(),
            true,
        )
    }

    fn t(name: &str) -> Teammate {
        roster().require(name).unwrap().clone()
    }

    #[test]
    fn bal_01_merge_rule() {
        let r = t("researcher");
        let f = t("codex-sol");
        let m = merge(&r, &f);
        assert_eq!(m.agent, HarnessKind::Codex);
        assert_eq!(m.model, f.model);
        assert_eq!(m.args, f.args);
        assert_eq!(m.env, f.env);
        assert_eq!(m.disallowed_tools, f.disallowed_tools);
        assert_eq!(m.permission_mode, f.permission_mode);
        assert_eq!(m.inherit_plugins, f.inherit_plugins);
        assert_eq!(m.mcp_servers, f.mcp_servers);
        assert_eq!(m.disabled_skills, f.disabled_skills);
        assert_eq!(m.subagent_model, f.subagent_model);
        assert_eq!(m.plugin_skills, f.plugin_skills);
        assert_eq!(m.name, "researcher");
        assert_eq!(m.brief_description, r.brief_description);
        assert_eq!(m.base, r.base);
        assert_eq!(m.persona, r.persona);
        assert_eq!(m.phase, r.phase);
        assert_eq!(m.skills, r.skills);
        assert_eq!((m.generic, m.offered), (r.generic, r.offered));
        assert_eq!(m.effort.as_deref(), Some("medium"));
        let mut xhigh_claude = r.clone();
        xhigh_claude.effort = Some("bogus".into());
        assert_eq!(merge(&xhigh_claude, &f).effort, f.effort);
    }

    #[test]
    fn merge_keeps_the_original_available_and_operator_skills() {
        let mut r = t("researcher");
        r.available_skills = vec!["trace".into()];
        r.operator_skills = Some(crate::roster::OperatorSkills {
            dir: "~/.agents/skills".into(),
            names: vec!["test-modernizer".into()],
        });
        let mut f = t("codex-sol");
        f.available_skills = vec!["debug".into()];
        f.operator_skills = None;
        let m = merge(&r, &f);
        assert_eq!(m.available_skills, r.available_skills);
        assert_eq!(m.operator_skills, r.operator_skills);
        assert_eq!(merge(&f, &r).operator_skills, None);
    }

    #[test]
    fn merge_keeps_the_system_prompt_only_on_claude() {
        let o = t("opus");
        assert!(o.system_prompt_text.is_some());
        let m = merge(&o, &t("codex-sol"));
        assert_eq!((m.system_prompt, m.system_prompt_text), (None, None));
        let m = merge(&o, &t("sonnet"));
        assert_eq!(m.system_prompt, o.system_prompt);
        assert_eq!(m.system_prompt_text, o.system_prompt_text);
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Owner {
        Requested,
        Fallback,
    }

    fn requested() -> Teammate {
        every_field("requested", true, HarnessKind::Codex, "gpt-6.2-sol", "high")
    }

    fn fallback(agent: HarnessKind, model: &str) -> Teammate {
        every_field("fallback", false, agent, model, "low")
    }

    macro_rules! owner_rows {
        ($m:expr, $req:expr, $fb:expr; $($owner:ident: [$($field:ident),* $(,)?]),* $(,)?) => {{
            let Teammate { $($($field,)*)* } = $m;
            [$($((
                stringify!($field),
                $owner,
                *$field == $req.$field,
                *$field == $fb.$field,
                $req.$field == $fb.$field,
            ),)*)*]
        }};
    }

    fn misplaced(only: Owner) -> Vec<String> {
        use Owner::{Fallback, Requested};
        let req = requested();
        let fb = fallback(HarnessKind::Claude, "opus");
        let m = merge(&req, &fb);
        let rows = owner_rows!(&m, req, fb;
            Requested: [
                name, brief_description, generic, offered, base, effort, skills, available_skills,
                operator_skills, phase, first_instruction, system_prompt, system_prompt_text,
                fallbacks, categories, hooks, persona,
            ],
            Fallback: [
                agent, model, subagent_model, inherit_plugins, plugin_dirs, permission_mode, tools,
                allowed_tools, disallowed_tools, allow_subagents, setting_sources, disable_skills,
                inherit_claudeai_skills, disabled_skills, plugin_skills, remote_control,
                worker_channel, settings, sandbox, horch_access, spawn_only, mcp_servers,
                mcp_config_files, args, env, trains_on_input, offer_when, skills_when, skill_links,
                requires, harness_defaults, compact_window, compact_at,
            ],
        );
        let same: Vec<&str> = rows.iter().filter(|r| r.4).map(|r| r.0).collect();
        assert!(same.is_empty(), "the 2 inputs share: {same:?}");
        rows.iter()
            .filter(|(_, owner, ..)| *owner == only)
            .filter(|(_, owner, from_req, from_fb, _)| match owner {
                Requested => !from_req,
                Fallback => !from_fb,
            })
            .map(|(field, owner, ..)| format!("{field} is not the {owner:?} value"))
            .collect()
    }

    #[test]
    fn mut_03_merge_takes_each_field_of_the_requested_teammate() {
        let wrong = misplaced(Owner::Requested);
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn mut_04_merge_takes_every_other_field_from_the_fallback() {
        let wrong = misplaced(Owner::Fallback);
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn mut_05_the_system_prompt_follows_the_requested_teammate_only_onto_claude() {
        let req = requested();
        let onto_claude = merge(&req, &fallback(HarnessKind::Claude, "opus"));
        assert_eq!(
            (onto_claude.system_prompt, onto_claude.system_prompt_text),
            (req.system_prompt.clone(), req.system_prompt_text.clone()),
            "onto claude"
        );
        for agent in [HarnessKind::Codex, HarnessKind::Pi] {
            let fb = fallback(agent, "fallback-model");
            assert!(fb.system_prompt.is_some() && fb.system_prompt_text.is_some());
            let m = merge(&req, &fb);
            assert_eq!(
                (m.system_prompt, m.system_prompt_text),
                (None, None),
                "onto {agent}"
            );
        }
    }

    #[test]
    fn mut_06_the_effort_is_the_requested_one_only_where_the_fallback_takes_it() {
        let fb = fallback(HarnessKind::Claude, "opus");
        let with = |effort: Option<&str>| {
            let mut req = requested();
            req.effort = effort.map(str::to_string);
            merge(&req, &fb).effort
        };
        let cases = [
            ("valid on the fallback", Some("high"), Some("high")),
            ("a codex level that claude lacks", Some("none"), Some("low")),
            ("no level of any harness", Some("bogus"), Some("low")),
            ("none requested", None, Some("low")),
        ];
        for (case, requested, want) in cases {
            assert_eq!(with(requested).as_deref(), want, "{case}");
        }
        let mut no_effort_model = fb.clone();
        no_effort_model.model = Some("claude-haiku-4-5".into());
        assert_eq!(
            merge(&requested(), &no_effort_model).effort.as_deref(),
            Some("low"),
            "a fallback model with no effort setting"
        );
    }

    #[test]
    fn bal_02_roster_rules() {
        let base = roster();
        let with = |name: &str, fallbacks: &[&str], edit: &dyn Fn(&mut Roster)| {
            let mut r = base.clone();
            let mut tm = r.require(name).unwrap().clone();
            tm.fallbacks = fallbacks.iter().map(|s| s.to_string()).collect();
            r.insert_for_test(tm);
            edit(&mut r);
            fallback_problems(&r)
        };
        let none = |_: &mut Roster| {};
        assert!(with("researcher", &["ghost"], &none)
            .iter()
            .any(|p| p.contains("does not exist")));
        assert!(with("researcher", &["smoke"], &none)
            .iter()
            .any(|p| p.contains("is not offered")));
        let reserved = |r: &mut Roster| {
            let mut a = r.require("codex-sol").unwrap().clone();
            a.name = "astra-worker".into();
            a.model = Some("gpt-6-astra".into());
            r.insert_for_test(a);
        };
        assert!(with("researcher", &["astra-worker"], &reserved)
            .iter()
            .any(|p| p.contains("not spawnable")));
        assert!(with("researcher", &["sonnet"], &none)
            .iter()
            .any(|p| p.contains("same pool")));
        assert!(with("researcher", &["opencode-pickle"], &none)
            .iter()
            .any(|p| p.contains("trains on its input")));
        let open_claude = |r: &mut Roster| {
            let mut s = r.require("sonnet").unwrap().clone();
            s.name = "loose".into();
            s.disallowed_tools.clear();
            r.insert_for_test(s);
        };
        assert!(with("codex-sol", &["loose"], &open_claude)
            .iter()
            .any(|p| p.contains("via loose") && p.contains("subagents")));
        assert!(with("researcher", &["codex-sol"], &none).is_empty());
    }

    fn bal_decide(
        r: &Roster,
        fixture: &str,
        req: &Teammate,
        mode: BalanceMode,
        flags: GateFlags,
    ) -> Decision {
        decide(req, r, &view(fixture), mode, flags)
    }

    fn check_ok_and_exhausted(r: &Roster, opus: &Teammate, plain: GateFlags, exact: GateFlags) {
        let auto = BalanceMode::Auto;
        let force = GateFlags {
            exact: false,
            force: true,
        };
        for mode in [BalanceMode::Off, BalanceMode::Advise, auto] {
            assert_eq!(
                bal_decide(r, "all-ok", opus, mode, plain),
                Decision::Spawn {
                    teammate: "opus".into(),
                    note: None
                }
            );
        }
        assert_eq!(
            bal_decide(r, "all-exhausted", opus, BalanceMode::Off, plain),
            Decision::Spawn {
                teammate: "opus".into(),
                note: None
            }
        );
        let adv = bal_decide(r, "all-exhausted", opus, BalanceMode::Advise, plain);
        assert!(
            matches!(&adv, Decision::Spawn { note: Some(n), .. } if n.starts_with("claude pool exhausted")),
            "{adv:?}"
        );
        let sub = bal_decide(r, "claude-exhausted-codex-ok", opus, auto, plain);
        assert!(
            matches!(&sub, Decision::Substitute { via, .. } if via == "codex-sol"),
            "{sub:?}"
        );
        assert_eq!(
            sub.line().unwrap(),
            "SUBSTITUTED: opus runs on codex-sol. Reason: claude 7d 100%, resets 2026-10-02T14:00Z."
        );
        assert!(matches!(
            bal_decide(r, "claude-exhausted-codex-ok", opus, auto, exact),
            Decision::Refuse { .. }
        ));
        let refused = bal_decide(r, "all-exhausted", opus, auto, plain);
        assert!(matches!(refused, Decision::Refuse { .. }));
        let line = refused.line().unwrap();
        assert!(line.starts_with("REFUSED: opus cannot start. claude exhausted (7d 100%, resets Fri 14:00Z). codex exhausted (7d 99%, resets Sat 19:16Z)."), "{line}");
        assert!(line.ends_with("Options: wait, --force, or choose a teammate yourself."));
        assert!(matches!(
            bal_decide(r, "all-exhausted", opus, auto, force),
            Decision::Spawn { note: Some(_), .. }
        ));
    }

    fn check_tight_and_unknown(
        r: &Roster,
        opus: &Teammate,
        sonnet: &Teammate,
        plain: GateFlags,
        exact: GateFlags,
    ) {
        let auto = BalanceMode::Auto;
        let tight_sub = bal_decide(r, "claude-tight-codex-ok", sonnet, auto, plain);
        assert!(
            matches!(&tight_sub, Decision::Substitute { via, .. } if via == "codex-terra"),
            "{tight_sub:?}"
        );
        let close = bal_decide(r, "claude-tight-codex-close", sonnet, auto, plain);
        assert!(
            matches!(&close, Decision::Spawn { note: Some(n), .. } if n.contains("Fallback codex-terra is ok")),
            "{close:?}"
        );
        assert!(matches!(
            bal_decide(r, "claude-tight-codex-ok", sonnet, auto, exact),
            Decision::Spawn { note: Some(_), .. }
        ));
        assert!(matches!(
            bal_decide(r, "claude-pace-tight", opus, auto, plain),
            Decision::Substitute { .. } | Decision::Spawn { note: Some(_), .. }
        ));
        assert!(matches!(
            bal_decide(r, "claude-unknown-codex-ok", opus, auto, plain),
            Decision::Substitute { .. }
        ));
        assert!(matches!(
            bal_decide(r, "claude-unknown-codex-ok", opus, auto, exact),
            Decision::Spawn { note: Some(_), .. }
        ));
        let mut lonely = opus.clone();
        lonely.fallbacks.clear();
        assert!(matches!(
            bal_decide(r, "claude-unknown-codex-ok", &lonely, auto, plain),
            Decision::Spawn { note: Some(_), .. }
        ));
        assert!(matches!(
            bal_decide(r, "claude-exhausted-codex-ok", &lonely, auto, plain),
            Decision::Refuse { .. }
        ));
        assert!(matches!(
            bal_decide(r, "claude-tight-codex-ok", &lonely, auto, plain),
            Decision::Spawn { note: Some(_), .. }
        ));
    }

    #[test]
    fn bal_03_decision_table() {
        let r = roster();
        let opus = t("opus");
        let sonnet = t("sonnet");
        let auto = BalanceMode::Auto;
        let plain = GateFlags::default();
        let exact = GateFlags {
            exact: true,
            force: false,
        };
        check_ok_and_exhausted(&r, &opus, plain, exact);
        check_tight_and_unknown(&r, &opus, &sonnet, plain, exact);

        let mut pi = t("pi");
        pi.model = Some("ollama/qwen3.8".into());
        assert!(matches!(
            bal_decide(&r, "local-broken", &pi, auto, plain),
            Decision::Refuse { .. }
        ));
        let luna = t("codex-luna");
        assert!(
            matches!(bal_decide(&r, "codex-not-allowed", &luna, auto, plain), Decision::Substitute { via, .. } if via == "sonnet")
        );
    }

    #[test]
    fn bal_09_never_trains_on_input() {
        let base = roster();
        let free: Vec<String> = base
            .names()
            .into_iter()
            .filter(|n| base.get(n).is_some_and(trains_on_input))
            .map(str::to_owned)
            .collect();
        assert!(!free.is_empty());
        for name in ["opus", "sonnet", "codex-sol", "pi", "prime"] {
            for f in &free {
                for order in [
                    vec![f.clone(), "codex-sol".into()],
                    vec!["codex-terra".into(), f.clone()],
                ] {
                    let mut r = base.clone();
                    let mut t = r.require(name).unwrap().clone();
                    t.fallbacks = order.clone();
                    r.insert_for_test(t);
                    assert!(
                        fallback_problems(&r)
                            .iter()
                            .any(|p| p.contains("trains on its input")),
                        "{name} {order:?}"
                    );
                }
            }
        }
        for fixture in [
            "all-ok",
            "all-exhausted",
            "claude-exhausted-codex-ok",
            "claude-unknown-codex-ok",
            "opencode-cooling",
        ] {
            for name in base.names() {
                let mut t = base.require(name).unwrap().clone();
                t.fallbacks = free
                    .iter()
                    .cloned()
                    .chain(["codex-sol".to_string()])
                    .collect();
                if let Decision::Substitute { via, .. } = decide(
                    &t,
                    &base,
                    &view(fixture),
                    BalanceMode::Auto,
                    GateFlags::default(),
                ) {
                    assert!(!free.contains(&via), "{fixture}: {name} -> {via}");
                }
            }
        }
    }

    #[test]
    fn rule_6_warns_on_claude_only_tools() {
        let mut r = roster();
        let mut t = r.require("researcher").unwrap().clone();
        t.persona.push_str("\nUse the `WebSearch` tool freely.\n");
        r.insert_for_test(t);
        let w = fallback_warnings(&r);
        assert!(
            w.iter()
                .any(|x| x.contains("researcher") && x.contains("WebSearch")),
            "{w:?}"
        );
        assert!(!names_tool("Finish the Task.", "Task"));
    }
}

#[cfg(test)]
mod agy_model_gate {
    use super::{decide, Decision, GateFlags};
    use crate::roster::{Roster, Teammate};
    use crate::routing::policy::{BalanceMode, Policy};
    use crate::routing::quota::{PoolReading, QuotaFile, QuotaView, Window, POOL_GOOGLE};

    const LISTED: [&str; 2] = ["gemini-4-neon-medium", "gemini-4-neon-high"];

    fn view(models: Option<&[&str]>) -> QuotaView {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/telemetry/quota/all-ok.json");
        let mut file = QuotaFile::read(&path).unwrap();
        let now = crate::clock::parse("2026-09-28T18:00:00Z").unwrap();
        file.pools.insert(
            POOL_GOOGLE.into(),
            PoolReading {
                windows: vec![Window::new(10_080, 0.1, None, Some("gemini".into()))],
                observed_at: Some(crate::clock::stamp(now)),
                models: models.map(|m| m.iter().map(|s| s.to_string()).collect()),
                ..Default::default()
            },
        );
        QuotaView::new(file, now, Policy::default(), true)
    }

    fn on_model(name: &str, model: &str) -> (Roster, Teammate) {
        let r = Roster::builtin().unwrap();
        let mut t = r.require(name).unwrap().clone();
        t.model = Some(model.into());
        (r, t)
    }

    fn line(d: &Decision) -> String {
        d.line().unwrap_or_default()
    }

    #[test]
    fn an_unlisted_model_with_a_fallback_runs_as_the_fallback() {
        let (r, t) = on_model("spec-writer", "gemini-3.8-flash");
        for mode in [BalanceMode::Auto, BalanceMode::Off] {
            let d = decide(&t, &r, &view(Some(&LISTED)), mode, GateFlags::default());
            assert!(
                matches!(&d, Decision::Substitute { via, .. } if via == "opus"),
                "{d:?}"
            );
            assert!(
                line(&d).contains("agy has no model gemini-3.8-flash: agy models does not list it"),
                "{}",
                line(&d)
            );
        }
    }

    #[test]
    fn an_unlisted_model_without_a_fallback_is_refused() {
        let (r, t) = on_model("antigravity", "gemini-3.8-flash");
        let d = decide(
            &t,
            &r,
            &view(Some(&LISTED)),
            BalanceMode::Auto,
            GateFlags::default(),
        );
        assert!(matches!(d, Decision::Refuse { .. }), "{d:?}");
        assert!(
            line(&d).starts_with("REFUSED: antigravity cannot start."),
            "{}",
            line(&d)
        );
        assert!(
            line(&d).contains("agy has no model gemini-3.8-flash"),
            "{}",
            line(&d)
        );
    }

    #[test]
    fn a_listed_model_spawns_without_a_line() {
        let (r, t) = on_model("spec-writer", "gemini-4-neon-medium");
        let d = decide(
            &t,
            &r,
            &view(Some(&LISTED)),
            BalanceMode::Auto,
            GateFlags::default(),
        );
        assert_eq!(line(&d), "", "{d:?}");
        assert!(matches!(d, Decision::Spawn { .. }));
    }

    #[test]
    fn a_missing_list_spawns_with_1_note_that_the_model_was_not_checked() {
        let (r, t) = on_model("spec-writer", "gemini-4-neon-medium");
        let d = decide(&t, &r, &view(None), BalanceMode::Auto, GateFlags::default());
        assert!(matches!(d, Decision::Spawn { .. }), "{d:?}");
        assert_eq!(
            line(&d),
            "NOTE: horch has no list from agy models, so it did not check the model gemini-4-neon-medium."
        );
    }

    #[test]
    fn rule_5_local_pool_work_never_falls_back_to_a_remote_or_unknown_pi_model() {
        use crate::harness::pi::PiLocality;
        use crate::routing::decision::{RoutingMode, RoutingProvenance};
        use crate::routing::eligible::{eligible_fallbacks, ExclusionReason, Verdict};
        use crate::routing::quota::{PoolReading, POOL_LOCAL, POOL_REMOTE};

        let mut r = Roster::builtin().unwrap();
        let mut local_mate = r.require("pi").unwrap().clone();
        local_mate.name = "local-worker".into();
        local_mate.model = Some("localbox/m-local".into());
        local_mate.fallbacks = vec!["remote-pi".into(), "unknown-pi".into()];
        let mut remote_pi = r.require("pi").unwrap().clone();
        remote_pi.name = "remote-pi".into();
        remote_pi.model = Some("cloudbox/m-remote".into());
        let mut unknown_pi = r.require("pi").unwrap().clone();
        unknown_pi.name = "unknown-pi".into();
        unknown_pi.model = Some("mystery/m-unknown".into());
        r.insert_for_test(local_mate.clone());
        r.insert_for_test(remote_pi.clone());
        r.insert_for_test(unknown_pi);

        let mut file = QuotaFile::default();
        file.pi_models
            .insert("localbox/m-local".into(), PiLocality::Local);
        file.pi_models
            .insert("cloudbox/m-remote".into(), PiLocality::Remote);
        file.pools.insert(
            POOL_LOCAL.into(),
            PoolReading {
                error: Some("local server down".into()),
                state: "broken".into(),
                ..PoolReading::default()
            },
        );
        let qv = QuotaView::new(file, crate::clock::now(), Policy::default(), true);

        let entries = eligible_fallbacks(&local_mate, &r, &qv);
        for fb in ["remote-pi", "unknown-pi"] {
            let entry = entries.iter().find(|e| e.teammate.as_str() == fb).unwrap();
            assert_eq!(
                entry.verdict,
                Verdict::Excluded(ExclusionReason::RemoteModel)
            );
        }

        let d = decide(
            &local_mate,
            &r,
            &qv,
            BalanceMode::Auto,
            GateFlags::default(),
        );
        assert!(matches!(d, Decision::Refuse { .. }), "{d:?}");

        let explicit = decide(&remote_pi, &r, &qv, BalanceMode::Auto, GateFlags::default());
        assert!(matches!(explicit, Decision::Spawn { .. }), "{explicit:?}");
        let prov =
            RoutingProvenance::from_decision(&remote_pi, &r, &qv, &explicit, RoutingMode::Auto)
                .unwrap()
                .unwrap();
        assert_eq!(prov.pool, POOL_REMOTE);
    }
}
