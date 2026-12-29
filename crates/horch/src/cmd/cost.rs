use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use horch_core::clock;
use horch_core::clock::civil::{DateTime, SecondsFormat, TimeDelta, Utc};
use horch_core::clock::local::in_local_zone;
use horch_core::execution::legacy::Record;
use horch_core::execution::store::ExecutionStore;
use horch_core::roster::{Phase, Roster};
use horch_core::runtime::RuntimeContext;
use horch_core::skills::InvocationPolicy;
use horch_core::telemetry::query::skill_graph::{self, LoadSource, MeasuredLoad, SkillTelemetry};
use horch_core::usage::{self, Locations, Missing, Price, Session, Span, Tokens};
use serde::Serialize;

use crate::output;

mod render;
mod tables;

pub use render::render;
pub use tables::{SkillUse, Tables};

pub const WINDOWS: [(&str, i64); 3] = [("30d", 30 * 24), ("7d", 7 * 24), ("24h", 24)];

pub struct CostArgs {
    pub text: bool,
    pub dir: Option<String>,
    pub reprice: Option<String>,
    pub pricing: Option<String>,
    pub since: Option<String>,
    pub records: Vec<String>,
    pub sessions: Vec<String>,
}

impl CostArgs {
    fn is_filtered(&self) -> bool {
        self.since.is_some() || !self.records.is_empty() || !self.sessions.is_empty()
    }
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub record_id: String,
    pub teammate: String,
    pub role: String,
    pub kind: String,
    pub agent: String,
    pub model: String,
    pub effort: Option<String>,
    pub family: String,
    pub calls: u64,
    pub tokens: Tokens,
    pub cost: f64,
    pub reprice_cost: Option<f64>,
    pub unpriced_models: Vec<String>,
    pub transcript: Option<PathBuf>,
    pub skills_used: BTreeMap<String, u64>,
    pub expected_unused: Vec<String>,
    #[serde(skip)]
    pub expected: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct NotPriced {
    pub record_id: String,
    pub teammate: String,
    pub agent: String,
    pub reason: Missing,
}

#[derive(Debug, Default, Serialize)]
pub struct Rollup {
    pub sessions: u64,
    pub calls: u64,
    pub tokens: Tokens,
    pub cost: f64,
    pub reprice_cost: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Window {
    pub name: String,
    pub start: Option<String>,
    pub end: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PartlyPriced {
    pub record_id: String,
    pub teammate: String,
    pub agent: String,
    pub models: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub window: Window,
    pub prices_as_of: &'static str,
    pub reprice: Option<String>,
    pub rows: Vec<Row>,
    pub not_priced: Vec<NotPriced>,
    pub by_teammate: BTreeMap<String, Rollup>,
    pub by_harness: BTreeMap<String, Rollup>,
    pub by_family: BTreeMap<String, Rollup>,
    pub total: Rollup,
    pub tables: Tables,
    pub skill_use: Vec<SkillUse>,
    pub partly_priced: Vec<PartlyPriced>,
}

pub struct Fleet {
    pub records: Vec<Record>,
    pub cli_loads: Vec<MeasuredLoad>,
}

impl From<Vec<Record>> for Fleet {
    fn from(records: Vec<Record>) -> Fleet {
        Fleet {
            records,
            cli_loads: Vec::new(),
        }
    }
}

pub fn cost(ctx: &RuntimeContext, args: CostArgs) -> Result<()> {
    let store = ExecutionStore::open_in(ctx)?;
    let fleet = Fleet {
        records: store.read()?,
        cli_loads: skill_graph::read_cli_loads(&ctx.paths.state_root),
    };
    let project = ctx.paths.project()?;
    let roster: Option<Roster> = super::load_roster(ctx, None).ok();
    let out = run(
        &args,
        fleet,
        roster.as_ref(),
        &Locations::from_context(ctx),
        clock::now(),
        &project,
        &ledger_label(&store),
    )?;
    if args.text {
        output::print(&out);
    } else {
        output::println(&out);
    }
    Ok(())
}

fn ledger_label(store: &ExecutionStore) -> String {
    format!("{} (task ledger session records)", store.db().display())
}

pub fn run(
    args: &CostArgs,
    fleet: impl Into<Fleet>,
    roster: Option<&Roster>,
    loc: &Locations,
    now: DateTime<Utc>,
    project: &Path,
    ledger: &str,
) -> Result<String> {
    let since = parse_since(args.since.as_deref())?;
    let fleet = fleet.into();
    let records = select_records(args, fleet.records)?;
    let prices = usage::load_prices(args.pricing.as_deref().map(Path::new))?;
    let reprice = checked_reprice(&prices, args.reprice.as_deref())?;
    let prefix = in_local_zone(now).format("%Y_%m_%d_%H%M%S").to_string();
    let mut read = read_all(&records, loc);
    add_cli_loads(&mut read, &records, fleet.cli_loads);
    let reports = Reports {
        args,
        read: &read,
        roster,
        prices: &prices,
        reprice,
        ledger,
    };
    if args.is_filtered() {
        reports.filtered(since, &prefix)
    } else {
        reports.windows(now, &prefix, project)
    }
}

fn parse_since(since: Option<&str>) -> Result<Option<String>> {
    since
        .map(|s| {
            clock::parse(s)
                .map(clock::stamp)
                .ok_or_else(|| anyhow::anyhow!("--since: '{s}' is not a date or an RFC 3339 time"))
        })
        .transpose()
}

fn checked_reprice<'a>(
    prices: &BTreeMap<String, Price>,
    model: Option<&'a str>,
) -> Result<Option<&'a str>> {
    model
        .map(|model| match usage::price_for(prices, model) {
            Some(_) => Ok(model),
            None => bail!(
                "--reprice: no price for '{model}' (known: {})",
                known(prices)
            ),
        })
        .transpose()
}

fn select_records(args: &CostArgs, mut records: Vec<Record>) -> Result<Vec<Record>> {
    if !args.records.is_empty() {
        records.retain(|r| {
            args.records
                .iter()
                .any(|k| *k == r.record_id || r.session_id.as_deref() == Some(k.as_str()))
        });
    }
    for extra in &args.sessions {
        let Some((agent, id)) = extra.split_once(':') else {
            bail!("--session takes <agent>:<session-id>, e.g. claude:0f10e145-...");
        };
        records.push(extra_record(agent, id));
    }
    Ok(records)
}

fn extra_record(agent: &str, id: &str) -> Record {
    Record {
        record_id: format!("extra:{id}"),
        session_id: Some(id.to_string()),
        agent: agent.to_string(),
        tier: "(outside ledger)".into(),
        model: String::new(),
        effort: None,
        phase: None,
        role: "extra".into(),
        status: String::new(),
        task: String::new(),
        history: Vec::new(),
        created_at: String::new(),
        updated_at: String::new(),
        ..Record::default()
    }
}

struct Reports<'a> {
    args: &'a CostArgs,
    read: &'a [(&'a Record, std::result::Result<Session, Missing>)],
    roster: Option<&'a Roster>,
    prices: &'a BTreeMap<String, Price>,
    reprice: Option<&'a str>,
    ledger: &'a str,
}

impl Reports<'_> {
    fn report(&self, window: Window) -> Report {
        report(self.read, self.roster, self.prices, self.reprice, window)
    }

    fn filtered(&self, since: Option<String>, prefix: &str) -> Result<String> {
        let window = Window {
            name: "custom".into(),
            start: since,
            end: None,
        };
        let report = self.report(window);
        if let Some(dir) = &self.args.dir {
            write_json(
                &Path::new(dir).join(format!("{prefix}_custom.json")),
                &report,
            )?;
        }
        if self.args.text {
            Ok(render(&report, self.ledger))
        } else {
            Ok(serde_json::to_string_pretty(&report)?)
        }
    }

    fn windows(&self, now: DateTime<Utc>, prefix: &str, project: &Path) -> Result<String> {
        let dir = self
            .args
            .dir
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| project.join("ai_docs/reports/cost"));
        let mut files = BTreeMap::new();
        let mut windows = BTreeMap::new();
        let mut text = String::new();
        for (name, hours) in WINDOWS {
            let start = clock::stamp(now - TimeDelta::hours(hours));
            let window = Window {
                name: name.to_string(),
                start: Some(start),
                end: Some(clock::stamp(now)),
            };
            let report = self.report(window);
            let path = dir.join(format!("{prefix}_{name}.json"));
            write_json(&path, &report)?;
            if self.args.text {
                text.push_str(&render(&report, self.ledger));
                text.push_str(&format!("\nFile: {}\n\n", path.display()));
            }
            windows.insert(name.to_string(), WindowTotals::of(&report));
            files.insert(name.to_string(), path);
        }
        if self.args.text {
            Ok(text)
        } else {
            let summary = Summary {
                generated_at: in_local_zone(now).to_rfc3339_opts(SecondsFormat::Secs, false),
                project: project.to_path_buf(),
                prices_as_of: PRICES_AS_OF,
                files,
                windows,
            };
            Ok(serde_json::to_string_pretty(&summary)?)
        }
    }
}

const PRICES_AS_OF: &str = "2026-12-22";

#[derive(Debug, Serialize)]
pub struct Summary {
    pub generated_at: String,
    pub project: PathBuf,
    pub prices_as_of: &'static str,
    pub files: BTreeMap<String, PathBuf>,
    pub windows: BTreeMap<String, WindowTotals>,
}

#[derive(Debug, Serialize)]
pub struct WindowTotals {
    pub start: Option<String>,
    pub end: Option<String>,
    pub sessions: u64,
    pub calls: u64,
    pub tokens: Tokens,
    pub cost: f64,
    pub unpriced_sessions: u64,
}

impl WindowTotals {
    fn of(r: &Report) -> Self {
        WindowTotals {
            start: r.window.start.clone(),
            end: r.window.end.clone(),
            sessions: r.total.sessions,
            calls: r.total.calls,
            tokens: r.total.tokens,
            cost: r.total.cost,
            unpriced_sessions: (r.not_priced.len() + r.partly_priced.len()) as u64,
        }
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(path, serde_json::to_string_pretty(value)? + "\n")
        .with_context(|| format!("writing {}", path.display()))
}

fn known(prices: &BTreeMap<String, Price>) -> String {
    prices.keys().cloned().collect::<Vec<_>>().join(", ")
}

fn family(phase: Option<Phase>, role: &str) -> String {
    match phase {
        _ if role == "extra" => "extra",
        Some(Phase::Research) => "research",
        Some(Phase::Plan) => "plan",
        Some(Phase::Implementation) => "build",
        Some(Phase::Validation) => "review",
        None => "other",
    }
    .to_string()
}

fn add_cli_loads(
    read: &mut [(&Record, std::result::Result<Session, Missing>)],
    records: &[Record],
    cli_loads: Vec<MeasuredLoad>,
) {
    let tel = SkillTelemetry::new(records, cli_loads, &[LoadSource::SkillsRead]);
    for (r, found) in read.iter_mut() {
        if let Ok(session) = found {
            session
                .skill_loads
                .extend(tel.loads_of(&r.record_id).map(|l| usage::SkillLoad {
                    ts: l.ts.clone(),
                    skill: l.skill.clone(),
                }));
        }
    }
}

fn expected_of(roster: Option<&Roster>, r: &Record) -> Vec<String> {
    let resolved: Vec<String> = (r.skills.iter())
        .filter(|s| {
            matches!(
                s.policy,
                InvocationPolicy::Explicit | InvocationPolicy::Deterministic
            )
        })
        .map(|s| s.id.as_str().to_string())
        .collect();
    if r.skills.is_empty() {
        expected_skills(roster, &r.tier)
    } else {
        resolved
    }
}

fn expected_skills(roster: Option<&Roster>, teammate: &str) -> Vec<String> {
    let Some(t) = roster.and_then(|r| r.get(teammate)) else {
        return Vec::new();
    };
    let mut out: Vec<String> = t.skills.clone();
    out.extend(t.operator_skills.iter().flat_map(|o| o.names.clone()));
    for (plugin, skills) in &t.plugin_skills {
        out.extend(skills.iter().map(|s| format!("{plugin}:{s}")));
    }
    out
}

pub fn read_all<'a>(
    records: &'a [Record],
    loc: &Locations,
) -> Vec<(&'a Record, std::result::Result<Session, Missing>)> {
    records
        .iter()
        .map(|r| {
            (
                r,
                usage::read_session_events(loc, &r.agent, r.session_id.as_deref()),
            )
        })
        .collect()
}

#[cfg(test)]
pub fn build(
    records: &[Record],
    roster: Option<&Roster>,
    loc: &Locations,
    prices: &BTreeMap<String, Price>,
    reprice: Option<&str>,
) -> Report {
    let window = Window {
        name: "all".into(),
        start: None,
        end: None,
    };
    report(&read_all(records, loc), roster, prices, reprice, window)
}

fn may_overlap(r: &Record, span: &Span) -> bool {
    if r.created_at.is_empty() {
        return true;
    }
    let last = r.updated_at.as_str().max(r.created_at.as_str());
    span.since.as_deref().is_none_or(|s| last >= s)
        && span
            .until
            .as_deref()
            .is_none_or(|u| r.created_at.as_str() < u)
}

pub fn report(
    read: &[(&Record, std::result::Result<Session, Missing>)],
    roster: Option<&Roster>,
    prices: &BTreeMap<String, Price>,
    reprice: Option<&str>,
    window: Window,
) -> Report {
    let span = Span {
        since: window.start.clone(),
        until: window.end.clone(),
    };
    let mut report = Report {
        window,
        prices_as_of: PRICES_AS_OF,
        reprice: reprice.map(str::to_string),
        rows: Vec::new(),
        not_priced: not_priced(read, &span),
        by_teammate: BTreeMap::new(),
        by_harness: BTreeMap::new(),
        by_family: BTreeMap::new(),
        total: Rollup::default(),
        tables: Tables::default(),
        skill_use: Vec::new(),
        partly_priced: Vec::new(),
    };
    let readable = read
        .iter()
        .filter_map(|(r, found)| found.as_ref().ok().map(|session| (*r, session)))
        .map(|(r, session)| (r, session, session.usage(&span)))
        .filter(|(_, _, used)| span.is_all() || !used.by_model.is_empty());
    for (r, session, used) in readable {
        let (cost, unpriced) = session.cost(&span, prices, &r.model);
        let tokens = used.tokens();
        let skills_used = skills_loaded(&used);
        let expected = expected_of(roster, r);
        let expected_unused = (expected.iter())
            .filter(|s| !skills_used.contains_key(*s))
            .cloned()
            .collect();
        report.add_row(Row {
            record_id: r.record_id.clone(),
            teammate: r.tier.clone(),
            role: r.role.clone(),
            kind: r.kind.clone(),
            agent: r.agent.clone(),
            model: models_text(&used, &r.model),
            effort: r.effort.clone(),
            family: family(r.phase, &r.role),
            calls: used.calls,
            tokens,
            cost,
            reprice_cost: reprice.and_then(|m| session.cost_as(&span, prices, m)),
            unpriced_models: unpriced,
            transcript: Some(session.path.clone()),
            skills_used,
            expected_unused,
            expected,
        });
    }
    report.tables = Tables::of(&report.rows);
    report.skill_use = tables::skill_use(&report.rows);
    report
}

fn not_priced(
    read: &[(&Record, std::result::Result<Session, Missing>)],
    span: &Span,
) -> Vec<NotPriced> {
    read.iter()
        .filter_map(|(r, found)| found.as_ref().err().map(|reason| (*r, reason)))
        .filter(|(r, _)| may_overlap(r, span))
        .map(|(r, reason)| NotPriced {
            record_id: r.record_id.clone(),
            teammate: r.tier.clone(),
            agent: r.agent.clone(),
            reason: reason.clone(),
        })
        .collect()
}

fn model_or<'a>(model: &'a str, launched: &'a str) -> &'a str {
    if model.is_empty() {
        launched
    } else {
        model
    }
}

fn skills_loaded(used: &usage::Usage) -> BTreeMap<String, u64> {
    used.skills
        .iter()
        .map(|(k, v)| (k.strip_prefix("horch:").unwrap_or(k).to_string(), *v))
        .collect()
}

fn models_text(used: &usage::Usage, launched: &str) -> String {
    let models: BTreeSet<&str> = used
        .by_model
        .keys()
        .map(|m| model_or(m, launched))
        .collect();
    models.into_iter().collect::<Vec<_>>().join(", ")
}

impl Report {
    fn add_row(&mut self, row: Row) {
        for (map, key) in [
            (&mut self.by_teammate, row.teammate.clone()),
            (&mut self.by_harness, row.agent.clone()),
            (&mut self.by_family, row.family.clone()),
        ] {
            add(map.entry(key).or_default(), &row);
        }
        add(&mut self.total, &row);
        if !row.unpriced_models.is_empty() {
            self.partly_priced.push(PartlyPriced {
                record_id: row.record_id.clone(),
                teammate: row.teammate.clone(),
                agent: row.agent.clone(),
                models: row.unpriced_models.clone(),
            });
        }
        self.rows.push(row);
    }
}

fn add(roll: &mut Rollup, row: &Row) {
    roll.sessions += 1;
    roll.calls += row.calls;
    roll.tokens.add(&row.tokens);
    roll.cost += row.cost;
    if let Some(r) = row.reprice_cost {
        roll.reprice_cost = Some(roll.reprice_cost.unwrap_or(0.0) + r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horch_core::clock::civil::TimeZone;
    use horch_core::execution::store::STATE_DB;

    fn record(
        id: &str,
        agent: &str,
        tier: &str,
        sid: Option<&str>,
        phase: Option<Phase>,
    ) -> Record {
        Record {
            record_id: id.into(),
            session_id: sid.map(str::to_owned),
            agent: agent.into(),
            tier: tier.into(),
            model: String::new(),
            effort: Some("medium".into()),
            phase,
            role: format!("{tier}-1"),
            status: "done".into(),
            task: String::new(),
            history: Vec::new(),
            created_at: "2026-09-24T00:00:00Z".into(),
            updated_at: String::new(),
            ..Record::default()
        }
    }

    #[test]
    fn fu_a20_a_skill_the_gating_closure_offers_is_not_expected() {
        use horch_core::roster::Teammate;
        use horch_core::skills::{SkillCatalog, SkillResolution};
        let teammate = Teammate {
            name: "baker".into(),
            skills: vec!["blender-baking".into()],
            ..Teammate::default()
        };
        let resolution =
            SkillResolution::read(SkillCatalog::bundled().unwrap(), None, None, |_| Ok(()))
                .unwrap();
        let plan = resolution.plan(&teammate).unwrap();
        assert!(plan.activated.len() > 1, "{:?}", plan.activated);
        let r = Record {
            skills: plan.activated,
            ..record("r1", "claude", "baker", None, None)
        };
        assert_eq!(expected_of(None, &r), ["blender-baking"]);
    }

    #[test]
    fn a_run_is_priced_per_worker_and_the_rest_is_listed_not_zeroed() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../horch-core/tests/fixtures/usage");
        let claude = home.join(".claude/projects/-proj");
        std::fs::create_dir_all(&claude).unwrap();
        std::fs::copy(fixtures.join("claude.jsonl"), claude.join("sid-c.jsonl")).unwrap();
        let codex = home.join(".codex/sessions/2026/09/24");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::copy(
            fixtures.join("codex.jsonl"),
            codex.join("rollout-2026-09-24T00-00-00-sid-x.jsonl"),
        )
        .unwrap();
        let loc = Locations {
            home: home.to_path_buf(),
            claude_projects: home.join(".claude/projects"),
            codex_sessions: home.join(".codex/sessions"),
            pi_sessions: home.join(".pi/agent/sessions"),
            opencode_db: home.join(".local/share/opencode/opencode.db"),
            sqlite3: "sqlite3".into(),
        };
        let records = vec![
            record(
                "r1",
                "claude",
                "backend-developer",
                Some("sid-c"),
                Some(Phase::Implementation),
            ),
            record(
                "r2",
                "codex",
                "codex-reviewer",
                Some("sid-x"),
                Some(Phase::Validation),
            ),
            record(
                "r3",
                "opencode",
                "opencode-pickle",
                Some("ses_1"),
                Some(Phase::Implementation),
            ),
            record(
                "r4",
                "codex",
                "codex-sol",
                None,
                Some(Phase::Implementation),
            ),
        ];
        let roster = Roster::builtin().unwrap();
        let prices = usage::builtin_prices();
        let report = build(
            &records,
            Some(&roster),
            &loc,
            &prices,
            Some("claude-opus-5-5"),
        );

        assert_eq!(report.rows.len(), 2);
        assert_eq!(report.not_priced.len(), 2);
        assert_eq!(
            report.not_priced[0].reason,
            Missing::NoTranscript,
            "no opencode.db here"
        );
        assert_eq!(report.not_priced[1].reason, Missing::NoSessionId);
        assert_eq!(report.by_family["build"].sessions, 1);
        assert_eq!(report.by_family["review"].sessions, 1);
        assert!(report.total.cost > 0.0);
        let sum: f64 = report.rows.iter().map(|r| r.cost).sum();
        assert!((report.total.cost - sum).abs() < 1e-12);
        assert!(report.total.reprice_cost.is_some());

        let backend = &report.rows[0];
        assert_eq!(backend.skills_used.get("tdd"), Some(&1));
        let backend_unused: Vec<String> = expected_skills(Some(&roster), "backend-developer")
            .into_iter()
            .filter(|s| s != "tdd")
            .collect();
        assert!(backend_unused.contains(&"api-contracts".to_string()));
        assert_eq!(backend.expected_unused, backend_unused);
        let reviewer = &report.rows[1];
        let reviewer_unused: Vec<String> = expected_skills(Some(&roster), "codex-reviewer")
            .into_iter()
            .filter(|s| s != "code-review")
            .collect();
        assert!(reviewer_unused.contains(&"security-review".to_string()));
        assert_eq!(reviewer.expected_unused, reviewer_unused);

        let md = render(&report, "ledger.json");
        assert!(md.contains("| claude claude-opus-5-5 medium | 1 |"), "{md}");
        assert!(md.contains("## Not priced"), "{md}");
        assert!(
            md.contains("opencode-pickle (opencode, r3): no transcript found"),
            "{md}"
        );
        assert!(md.contains("| cost on claude-opus-5-5 |"), "{md}");
    }

    const NOW: &str = "2026-10-07T10:00:00Z";

    fn claude_line(at: &str, id: &str, out: u64, skill: Option<&str>) -> String {
        let content = match skill {
            Some(s) => serde_json::json!([{
                "type": "tool_use", "id": format!("tu-{id}"), "name": "Skill",
                "input": {"skill": s},
            }]),
            None => serde_json::json!([]),
        };
        serde_json::json!({
            "type": "assistant", "timestamp": at,
            "message": {
                "id": id, "role": "assistant", "model": "claude-opus-5-5",
                "content": content,
                "usage": {"input_tokens": 2, "cache_read_input_tokens": 1000,
                          "cache_creation_input_tokens": 50, "output_tokens": out},
            },
        })
        .to_string()
    }

    fn fleet(root: &Path) -> (Locations, Vec<Record>) {
        let home = root.join("home");
        let dir = home.join(".claude/projects/-p");
        std::fs::create_dir_all(&dir).unwrap();
        let w1 = [
            claude_line("2026-08-28T10:00:00Z", "a1", 100, Some("horch:tdd")),
            claude_line("2026-09-27T10:00:00Z", "a2", 200, None),
            claude_line("2026-10-04T10:00:00Z", "a3", 300, None),
            claude_line("2026-10-07T08:00:00Z", "a4", 400, Some("horch:check")),
        ];
        std::fs::write(dir.join("sid-w1.jsonl"), w1.join("\n") + "\n").unwrap();
        let o1 = [claude_line("2026-10-07T09:00:00Z", "b1", 1000, None)];
        std::fs::write(dir.join("sid-o1.jsonl"), o1.join("\n") + "\n").unwrap();
        let rec =
            |id: &str, sid: Option<&str>, tier: &str, kind: &str, life: (&str, &str)| Record {
                record_id: id.into(),
                session_id: sid.map(str::to_owned),
                agent: "claude".into(),
                tier: tier.into(),
                model: "claude-opus-5-5".into(),
                effort: Some("medium".into()),
                phase: Some(Phase::Implementation),
                role: format!("{tier}-1"),
                status: "done".into(),
                kind: kind.into(),
                project: Some("/p".into()),
                created_at: life.0.into(),
                updated_at: life.1.into(),
                ..Record::default()
            };
        let records = vec![
            rec(
                "w1",
                Some("sid-w1"),
                "backend-developer",
                "worker",
                ("2026-08-28T09:59:00Z", "2026-10-07T08:00:00Z"),
            ),
            rec(
                "o1",
                Some("sid-o1"),
                "orchestrator",
                "orchestrator",
                ("2026-10-07T08:59:00Z", "2026-10-07T09:00:00Z"),
            ),
            rec(
                "gone",
                None,
                "researcher",
                "worker",
                ("2026-09-17T00:00:00Z", "2026-09-17T00:00:00Z"),
            ),
        ];
        let loc = Locations::under_home(&home, &horch_core::runtime::Inherited::default());
        (loc, records)
    }

    fn args() -> CostArgs {
        CostArgs {
            text: false,
            dir: None,
            reprice: None,
            pricing: None,
            since: None,
            records: Vec::new(),
            sessions: Vec::new(),
        }
    }

    fn now() -> DateTime<Utc> {
        clock::parse(NOW).unwrap()
    }

    fn prefix() -> String {
        in_local_zone(now()).format("%Y_%m_%d_%H%M%S").to_string()
    }

    fn read_json(path: &Path) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn tel_13_no_filter_writes_3_window_files_that_count_calls_by_their_own_time() {
        let tmp = tempfile::tempdir().unwrap();
        let (loc, records) = fleet(tmp.path());
        let project = tmp.path().join("proj");
        let out = run(&args(), records, None, &loc, now(), &project, "ledger.json").unwrap();

        let summary: serde_json::Value = serde_json::from_str(&out).unwrap();
        let dir = project.join("ai_docs/reports/cost");
        assert_3_window_files(&summary, &dir);
        assert_eq!(summary["project"], project.to_str().unwrap());
        let generated = summary["generated_at"].as_str().unwrap();
        assert!(
            DateTime::parse_from_rfc3339(generated).is_ok(),
            "{generated}"
        );
        assert!(
            !generated.ends_with('Z')
                || in_local_zone(clock::now()).offset().local_minus_utc() == 0
        );

        assert_window_totals(&summary);

        let day = read_json(&dir.join(format!("{}_24h.json", prefix())));
        assert_day_report(&day);
        let month = read_json(&dir.join(format!("{}_30d.json", prefix())));
        assert_eq!(month["not_priced"][0]["record_id"], "gone");
        assert_eq!(summary["windows"]["30d"]["unpriced_sessions"], 1);

        assert_teammate_table(&month);
    }

    fn assert_3_window_files(summary: &serde_json::Value, dir: &Path) {
        for name in ["30d", "7d", "24h"] {
            let want = dir.join(format!("{}_{name}.json", prefix()));
            assert!(want.is_file(), "{}", want.display());
            assert_eq!(summary["files"][name], want.to_str().unwrap());
        }
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 3);
    }

    fn assert_window_totals(summary: &serde_json::Value) {
        for (name, calls, sessions) in [("24h", 2, 2), ("7d", 3, 2), ("30d", 4, 2)] {
            let w = &summary["windows"][name];
            assert_eq!(w["calls"], calls, "{name}");
            assert_eq!(w["sessions"], sessions, "{name}");
            assert_eq!(w["end"], NOW, "{name}");
        }
        assert_eq!(summary["windows"]["24h"]["start"], "2026-10-06T10:00:00Z");
        assert_eq!(summary["windows"]["30d"]["start"], "2026-09-07T10:00:00Z");
    }

    fn assert_day_report(day: &serde_json::Value) {
        assert_eq!(day["window"]["name"], "24h");
        assert_eq!(day["window"]["start"], "2026-10-06T10:00:00Z");
        assert_eq!(day["prices_as_of"], "2026-12-22");
        let w1 = day["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["record_id"] == "w1")
            .unwrap();
        assert_eq!(w1["calls"], 1);
        assert_eq!(w1["tokens"]["output"], 400);
        assert_eq!(w1["skills_used"], serde_json::json!({"check": 1}));
        assert_eq!(day["not_priced"].as_array().unwrap().len(), 0);

        let tiers = day["tables"]["tiers"].as_array().unwrap();
        assert_eq!(tiers.len(), 2);
        assert_eq!(tiers[0]["key"], "claude claude-opus-5-5 medium");
        assert_eq!(tiers[1]["key"], "all");
        assert_eq!(tiers[1]["sessions"], 1);
        let orch = day["tables"]["orchestrator"].as_array().unwrap();
        assert_eq!(orch[0]["output"], 1000);
        assert!(day["skill_use"].is_array());
    }

    fn assert_teammate_table(month: &serde_json::Value) {
        let mates = month["tables"]["teammates"].as_array().unwrap();
        let keys: Vec<&str> = mates.iter().map(|t| t["key"].as_str().unwrap()).collect();
        assert_eq!(keys, ["backend-developer", "orchestrator"]);
        assert_eq!(mates[0]["calls"], 3);
        assert_eq!(mates[0]["output"], 900);
        assert_eq!(mates[0]["mean_output"], 900.0);
        assert_eq!(mates[0]["cache_write"], 150);
        for key in [
            "sessions",
            "calls",
            "input",
            "output",
            "cache_read",
            "cache_write",
            "cost",
            "mean_input",
            "mean_output",
            "mean_cache_read",
            "mean_cache_write",
            "mean_cost",
        ] {
            assert!(mates[0].get(key).is_some(), "{key}");
        }
    }

    fn keys(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    out.push(k.clone());
                    keys(x, out);
                }
            }
            serde_json::Value::Array(xs) => xs.iter().for_each(|x| keys(x, out)),
            _ => {}
        }
    }

    #[test]
    fn tel_15_no_report_field_recommends_anything() {
        let tmp = tempfile::tempdir().unwrap();
        let (loc, records) = fleet(tmp.path());
        let project = tmp.path().join("proj");
        let roster = Roster::builtin().unwrap();
        let out = run(&args(), records, Some(&roster), &loc, now(), &project, "l").unwrap();
        let mut all = Vec::new();
        keys(&serde_json::from_str(&out).unwrap(), &mut all);
        let dir = project.join("ai_docs/reports/cost");
        for f in std::fs::read_dir(&dir).unwrap() {
            keys(&read_json(&f.unwrap().path()), &mut all);
        }
        assert!(all.contains(&"mean_cost".to_string()));
        for key in &all {
            for word in [
                "recommend",
                "should",
                "suggest",
                "best",
                "prefer",
                "rank",
                "advice",
            ] {
                assert!(!key.contains(word), "{key}");
            }
        }
        let a = CostArgs {
            since: Some("2026-10-01".into()),
            text: true,
            ..args()
        };
        let (loc, records) = fleet(tmp.path());
        let text = run(&a, records, None, &loc, now(), &project, "l").unwrap();
        assert!(
            text.contains("not an input to routing, model or teammate choice"),
            "{text}"
        );
    }

    #[test]
    fn tel_12_text_prints_the_tables_and_dir_moves_the_files() {
        let tmp = tempfile::tempdir().unwrap();
        let (loc, records) = fleet(tmp.path());
        let project = tmp.path().join("proj");
        let dir = tmp.path().join("elsewhere");
        let a = CostArgs {
            text: true,
            dir: Some(dir.to_str().unwrap().into()),
            ..args()
        };
        let roster = Roster::builtin().unwrap();
        let out = run(
            &a,
            records,
            Some(&roster),
            &loc,
            now(),
            &project,
            "ledger.json",
        )
        .unwrap();
        assert!(!project.join("ai_docs").exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        for name in ["30d", "7d", "24h"] {
            assert!(out.contains(&format!("# Fleet cost: {name}\n")), "{out}");
        }
        assert!(
            out.contains("## Per tier, workers only (orchestrator excluded)"),
            "{out}"
        );
        assert!(out.contains("## Orchestrator"), "{out}");
        assert!(out.contains("## Per teammate"), "{out}");
        assert!(out.contains("## Skill use"), "{out}");
        assert!(out.contains("Informational: spend telemetry"), "{out}");
        assert!(
            out.contains("| backend-developer | 1 | 1 | 2 | 400 | 1,000 | 50 | $"),
            "{out}"
        );
        assert!(out.contains("tdd 0/1"), "{out}");
        assert!(!out.contains("tdd 1/1"), "{out}");
        assert!(out.contains("check 1/1"), "{out}");
    }

    #[test]
    fn tel_14_a_filter_prints_one_report_and_writes_only_with_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let (loc, records) = fleet(tmp.path());
        let project = tmp.path().join("proj");
        let a = CostArgs {
            since: Some("2026-10-04".into()),
            ..args()
        };
        let out = run(&a, records.clone(), None, &loc, now(), &project, "l").unwrap();
        assert!(!project.exists());
        let r: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(r["window"]["name"], "custom");
        assert_eq!(r["window"]["start"], "2026-10-04T00:00:00Z");
        assert_eq!(r["total"]["calls"], 3);
        assert_eq!(r["rows"][0]["tokens"]["output"], 700);

        let a = CostArgs {
            records: vec!["o1".into()],
            dir: Some(tmp.path().join("d").to_str().unwrap().into()),
            ..args()
        };
        let out = run(&a, records.clone(), None, &loc, now(), &project, "l").unwrap();
        let r: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(r["rows"].as_array().unwrap().len(), 1);
        assert_eq!(r["window"]["start"], serde_json::Value::Null);
        let file = tmp
            .path()
            .join("d")
            .join(format!("{}_custom.json", prefix()));
        assert_eq!(read_json(&file), r);

        let a = CostArgs {
            since: Some("last tuesday".into()),
            ..args()
        };
        let err = run(&a, records, None, &loc, now(), &project, "l").unwrap_err();
        assert!(err.to_string().contains("--since"), "{err}");
    }

    #[test]
    fn the_flags_fail_with_their_messages_and_session_adds_a_record() {
        let tmp = tempfile::tempdir().unwrap();
        let (loc, records) = fleet(tmp.path());
        let project = tmp.path().join("proj");
        let fail = |a: CostArgs| {
            run(&a, records.clone(), None, &loc, now(), &project, "l")
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            fail(CostArgs {
                since: Some("last tuesday".into()),
                ..args()
            }),
            "--since: 'last tuesday' is not a date or an RFC 3339 time"
        );
        assert_eq!(
            fail(CostArgs {
                sessions: vec!["nocolon".into()],
                ..args()
            }),
            "--session takes <agent>:<session-id>, e.g. claude:0f10e145-..."
        );
        let msg = fail(CostArgs {
            reprice: Some("no-such-model".into()),
            ..args()
        });
        assert!(
            msg.starts_with("--reprice: no price for 'no-such-model' (known: "),
            "{msg}"
        );
        let out = run(
            &CostArgs {
                sessions: vec!["claude:abc".into()],
                ..args()
            },
            Vec::new(),
            None,
            &loc,
            now(),
            &project,
            "l",
        )
        .unwrap();
        let r: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(r["not_priced"][0]["record_id"], "extra:abc");
        assert_eq!(r["not_priced"][0]["teammate"], "(outside ledger)");
        assert_eq!(r["not_priced"][0]["agent"], "claude");
    }

    #[test]
    fn tel_10_a_window_equals_horch_usage_over_the_same_range() {
        use horch_core::telemetry::collect::{Collector, Probing};
        use horch_core::telemetry::store;
        let tmp = tempfile::tempdir().unwrap();
        let (loc, records) = fleet(tmp.path());
        let state = tmp.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(
            state.join("-p.json"),
            serde_json::to_string(&records).unwrap(),
        )
        .unwrap();
        let env = horch_core::runtime::MapEnv::new("/")
            .with("HOME", &loc.home.to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        Collector::open_in(&ctx, loc.clone(), Probing::Never, now())
            .unwrap()
            .tick(now())
            .unwrap();
        let events = store::read_all(&horch_core::telemetry::dir(&state));
        assert!(!events.is_empty());

        let prices = usage::builtin_prices();
        for (name, hours) in WINDOWS {
            let start = clock::stamp(now() - TimeDelta::hours(hours));
            let span = Span::new(Some(&start), Some(NOW));
            let window = Window {
                name: name.into(),
                start: span.since.clone(),
                end: span.until.clone(),
            };
            let report = report(&read_all(&records, &loc), None, &prices, None, window);
            let mut want: BTreeMap<String, (Tokens, f64)> = BTreeMap::new();
            for e in events.iter().filter(|e| span.contains(&e.ts)) {
                let w = want.entry(e.record_id.clone()).or_default();
                w.0.add(&e.tokens.priced());
                w.1 += e.cost_usd.unwrap();
            }
            assert_eq!(report.rows.len(), want.len(), "{name}");
            for row in &report.rows {
                let (tokens, cost) = &want[&row.record_id];
                assert_eq!(&row.tokens, tokens, "{name} {}", row.record_id);
                assert!((row.cost - cost).abs() < 1e-6, "{name} {}", row.record_id);
            }
        }
    }

    #[test]
    fn trf_45_cost_ledger_label_names_the_task_ledger() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/p");
        let label = ledger_label(&store);
        let db = store.db().display().to_string();
        assert_eq!(label, format!("{db} (task ledger session records)"));
        assert!(!label.contains(".json"), "{label}");
    }
}
