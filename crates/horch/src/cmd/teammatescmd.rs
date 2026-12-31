use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use horch_core::harness::HarnessKind;
use horch_core::roster::{model_takes_effort, ProjectFacts, Roster, Teammate, TEMPLATE};
use horch_core::runtime::RuntimeContext;
use horch_core::skill_graph::search::{
    skills_to_name, ticket_query, LeftOut, SearchRequest, SearchResponse, Searcher, SkillHit,
    TeammateHit,
};
use horch_core::taskledger::map::ticket_facts;
use horch_core::taskledger::model::{SearchKind, SearchSource};
use horch_core::taskledger::searches::{offered_teammates, Caller, NewSearch};
use horch_core::usage;
use horch_core::workspace::paneshell::shell_word;
use serde::Serialize;

use super::skillscmd::{self, GraphSources};
use crate::output;

pub fn list(ctx: &RuntimeContext, json: bool) -> Result<()> {
    let roster = super::load_roster(ctx, None)?;
    if json {
        let all: Vec<_> = roster
            .names()
            .iter()
            .map(|n| roster.get(n).unwrap())
            .collect();
        output::println(&serde_json::to_string_pretty(&all)?);
    } else {
        output::print(&roster_text(ctx, &roster));
    }
    Ok(())
}

fn roster_text(ctx: &RuntimeContext, roster: &Roster) -> String {
    let mut out = roster_header(roster);
    let width = roster
        .names()
        .iter()
        .map(|n| n.len())
        .max()
        .unwrap_or(0)
        .max(4);
    offered_section(&mut out, ctx, roster, width);
    not_offered_section(&mut out, roster, width);
    out
}

fn roster_header(roster: &Roster) -> String {
    if roster.sources.is_empty() {
        return "Roster: compiled-in only\n\n".to_string();
    }
    let dirs: Vec<String> = roster
        .sources
        .iter()
        .map(|d| d.display().to_string())
        .collect();
    format!("Roster: compiled-in, overlaid by {}\n\n", dirs.join(", "))
}

fn effective_model_cell(ctx: &RuntimeContext, t: &Teammate) -> String {
    let model = t
        .model
        .clone()
        .or_else(|| t.agent.adapter().resolve_default_model(ctx));
    match model {
        Some(m) => match t.agent.adapter().model_locality(ctx, &m) {
            Some(loc) => format!("{m} ({loc})"),
            None => m,
        },
        None => "-".to_string(),
    }
}

fn offered_section(out: &mut String, ctx: &RuntimeContext, roster: &Roster, width: usize) {
    let offered = roster.offered();
    let agent_width = offered
        .iter()
        .map(|t| t.agent.as_str().len())
        .max()
        .unwrap_or(0)
        .max(5);
    let cells: Vec<String> = offered
        .iter()
        .map(|t| effective_model_cell(ctx, t))
        .collect();
    let model_width = cells.iter().map(String::len).max().unwrap_or(0).max(5);
    out.push_str("OFFERED TO THE ORCHESTRATOR\n");
    let indexed: Vec<(&&Teammate, &String)> = offered.iter().zip(cells.iter()).collect();
    let (specialists, generics): (Vec<_>, Vec<_>) =
        indexed.into_iter().partition(|(t, _)| !t.generic);
    let groups: [(&str, Vec<(&&Teammate, &String)>); 2] = [
        ("specialists", specialists),
        ("generic fallbacks", generics),
    ];
    for (label, group) in groups.iter().filter(|(_, g)| !g.is_empty()) {
        out.push_str(&format!("  {label}:\n"));
        for (t, model_cell) in group {
            out.push_str(&format!(
                "    {:<width$}  {:<agent_width$}  {:<model_width$}  {}\n",
                t.name,
                t.agent.as_str(),
                model_cell,
                t.brief_description,
            ));
            if !t.offer_when.is_empty() {
                out.push_str(&format!(
                    "    {:<width$}  offered when the project has: {}\n",
                    "",
                    t.offer_when.join(", "),
                ));
            }
        }
    }
}

fn not_offered_section(out: &mut String, roster: &Roster, width: usize) {
    let not_offered: Vec<_> = roster
        .names()
        .into_iter()
        .filter_map(|n| roster.get(n))
        .filter(|t| !t.offered)
        .collect();
    if not_offered.is_empty() {
        return;
    }
    out.push_str("\nNOT OFFERED (never in the orchestrator's context)\n");
    for t in not_offered {
        out.push_str(&format!(
            "    {:<width$}  {}\n",
            t.name, t.brief_description,
        ));
    }
}

#[derive(Debug, Serialize)]
pub struct MatrixRow {
    pub name: String,
    pub agent: String,
    pub model: String,
    pub effort: String,
    pub effort_is_explicit: bool,
    pub phase: String,
    pub categories: Vec<String>,
    pub skills: Vec<String>,
    pub plugin_skills: Vec<String>,
    pub available_skills: Vec<String>,
    pub operator_skills: Vec<String>,
    pub offer_when: Vec<String>,
    pub requires: Vec<String>,
    pub offered: bool,
    pub generic: bool,
    pub trains_on_input: bool,
    pub price_in: Option<f64>,
    pub price_out: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locality: Option<String>,
}

#[cfg(test)]
pub fn matrix_row(t: &Teammate) -> MatrixRow {
    matrix_row_with(t, None)
}

fn matrix_row_in(ctx: &RuntimeContext, t: &Teammate) -> MatrixRow {
    matrix_row_with(t, Some(ctx))
}

fn matrix_row_with(t: &Teammate, ctx: Option<&RuntimeContext>) -> MatrixRow {
    let resolved = t
        .model
        .clone()
        .or_else(|| ctx.and_then(|c| t.agent.adapter().resolve_default_model(c)));
    let locality = resolved
        .as_deref()
        .and_then(|m| ctx.and_then(|c| t.agent.adapter().model_locality(c, m)))
        .map(str::to_string);
    let model = resolved.unwrap_or_else(|| "-".into());
    let effort = match &t.effort {
        Some(e) => e.clone(),
        None if !model_takes_effort(t.agent, &model) => "n/a".into(),
        None if t.agent == HarnessKind::Codex => "inherits config.toml".into(),
        None => "agent default".into(),
    };
    let price = usage::price_for(&usage::builtin_prices(), &model)
        .map(|p| p.at(&horch_core::clock::now_stamp()).clone());
    MatrixRow {
        name: t.name.clone(),
        agent: t.agent.to_string(),
        effort_is_explicit: t.effort.is_some(),
        effort,
        phase: t.phase.map(|p| p.to_string()).unwrap_or_else(|| "-".into()),
        categories: t.categories.iter().map(|c| c.as_str().to_owned()).collect(),
        skills: t.skills.clone(),
        plugin_skills: t
            .plugin_skills
            .iter()
            .flat_map(|(p, skills)| skills.iter().map(move |s| format!("{p}:{s}")))
            .collect(),
        available_skills: t.available_skills.clone(),
        operator_skills: t
            .operator_skills
            .iter()
            .flat_map(|o| {
                let dir = o.dir.trim_end_matches('/');
                o.names.iter().map(move |n| format!("{dir}/{n}"))
            })
            .collect(),
        offer_when: t.offer_when.clone(),
        requires: t.requires.iter().map(|r| r.as_str().to_string()).collect(),
        offered: t.offered,
        generic: t.generic,
        trains_on_input: t.trains_on_input,
        price_in: price.as_ref().map(|p| p.input),
        price_out: price.as_ref().map(|p| p.output),
        locality,
        model,
    }
}

pub fn matrix(ctx: &RuntimeContext, json: bool) -> Result<()> {
    let roster = super::load_roster(ctx, None)?;
    let rows: Vec<MatrixRow> = roster
        .names()
        .iter()
        .filter_map(|n| roster.get(n))
        .filter(|t| t.agent != HarnessKind::None)
        .map(|t| matrix_row_in(ctx, t))
        .collect();
    if json {
        output::println(&serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    output::print(&matrix_table(&rows));
    Ok(())
}

fn matrix_table(rows: &[MatrixRow]) -> String {
    let list = |items: &[String]| {
        if items.is_empty() {
            "-".to_string()
        } else {
            items.join(", ")
        }
    };
    let mut out = String::from(
        "| teammate | agent | model | effort | phase | categories | expected skills | available skills | $/MTok in/out | notes |\n\
         |---|---|---|---|---|---|---|---|---|---|\n",
    );
    for r in rows {
        let mut skills = r.skills.clone();
        skills.extend(r.plugin_skills.iter().cloned());
        skills.extend(r.operator_skills.iter().map(|s| format!("operator:{s}")));
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            r.name,
            r.agent,
            r.model,
            r.effort,
            r.phase,
            list(&r.categories),
            list(&skills),
            list(&r.available_skills),
            price_cell(r),
            row_notes(r).join(", "),
        ));
    }
    out
}

fn price_cell(r: &MatrixRow) -> String {
    match (r.price_in, r.price_out) {
        (Some(i), Some(o)) => format!("{i} / {o}"),
        _ => "unknown".into(),
    }
}

fn row_notes(r: &MatrixRow) -> Vec<String> {
    let mut notes: Vec<String> = [
        (!r.offered, "not offered".to_string()),
        (r.generic, "generic".to_string()),
        (r.trains_on_input, "trains on input".to_string()),
        (
            !r.effort_is_explicit && r.effort == "inherits config.toml",
            "effort unset".to_string(),
        ),
        (
            !r.offer_when.is_empty(),
            format!("offer when {}", r.offer_when.join(" or ")),
        ),
        (
            !r.requires.is_empty(),
            format!("requires {}", r.requires.join(", ")),
        ),
    ]
    .into_iter()
    .filter_map(|(on, label)| on.then_some(label))
    .collect();
    if let Some(loc) = &r.locality {
        notes.push(loc.clone());
    }
    notes
}

pub fn check(ctx: &RuntimeContext) -> Result<ExitCode> {
    let roster = super::load_roster_unwarned(ctx, None)?;
    let problems = roster.check();
    for w in horch_core::roster::validation::fallback_warnings(&roster) {
        eprintln!("warning: {w}");
    }
    for w in horch_core::roster::validation::operator_skill_warnings(&roster) {
        eprintln!("warning: {w}");
    }
    for w in horch_core::roster::validation::context_policy_warnings(&roster) {
        eprintln!("warning: {w}");
    }
    if problems.is_empty() {
        output::println(&format!(
            "roster ok: {} teammates, {} offered to the orchestrator",
            roster.names().len(),
            roster.offered().len()
        ));
        return Ok(ExitCode::SUCCESS);
    }
    let mut out = String::new();
    for p in &problems {
        out.push_str(&format!("  {p}\n"));
    }
    eprint!("{out}");
    eprintln!("{} problem(s) in the roster", problems.len());
    Ok(ExitCode::FAILURE)
}

pub fn new(ctx: &RuntimeContext, name: &str, dir: Option<&str>) -> Result<()> {
    if name.starts_with('_') {
        bail!("a leading '_' means 'not parsed as a teammate'; pick another name");
    }
    let dir = match dir {
        Some(d) => PathBuf::from(d),
        None => match &ctx.bins.roster_override {
            Some(d) => d.clone(),
            None => bail!(
                "no target directory: pass --dir, or set HORCH_TEAMMATES_DIR to the \
                 teammates/ folder you want to add to"
            ),
        },
    };
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(format!("{name}.md"));
    if path.exists() {
        bail!("{} already exists", path.display());
    }

    let body = TEMPLATE.replace("name: my-teammate", &format!("name: {name}"));
    std::fs::write(&path, body).with_context(|| format!("writing {}", path.display()))?;
    output::println(&path.display().to_string());
    eprintln!("Edit brief_description first - it is the only field the orchestrator reads.");
    eprintln!(
        "Then check that search finds it: horch skills graph check --teammate {}",
        shell_word(name)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use horch_core::roster::{Roster, Teammate, TEMPLATE};
    use horch_core::skill_graph::Category;
    use horch_core::taskledger::model::WorkKind;

    const TICKET: &str = "# 3: Tune the kiwi press\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `durian-dev`\n**Kind:** report\n**Check:** `cargo test durian`\n\n## Goal\n\nMeasure the kiwi press.\n\n## Steps\n\n1. Read the durian notes.\n";

    #[test]
    fn fu_b08_a_ticket_file_adds_only_its_title_and_goal_to_the_query() {
        let request = super::ticket_request("press speed", Some(TICKET));
        assert_eq!(
            request.query,
            "press speed\n3: Tune the kiwi press\n\nMeasure the kiwi press."
        );
        assert_eq!(super::ticket_request("press", None).query, "press");
    }

    #[test]
    fn fu_b10_a_ticket_file_gives_its_kind_to_the_search() {
        let request = super::ticket_request("press", Some(TICKET));
        assert_eq!(request.work_kind, Some(WorkKind::Report));
        assert_eq!(super::ticket_request("press", None).work_kind, None);
    }

    #[test]
    fn fu_b12_the_model_tier_teammates_are_generic() {
        let roster = Roster::builtin().unwrap();
        for name in ["opus-domain", "opus-hardening", "sonnet-feature"] {
            assert!(
                super::matrix_row(roster.require(name).unwrap()).generic,
                "{name}"
            );
        }
    }

    #[test]
    fn fu_b13_the_matrix_shows_the_categories() {
        let t = Teammate {
            name: "kiwi-dev".into(),
            categories: vec![Category::Rust, Category::Backend],
            ..Teammate::default()
        };
        let row = super::matrix_row(&t);
        assert_eq!(row.categories, ["rust", "backend"]);
        let table = super::matrix_table(&[row]);
        let header = table.lines().next().unwrap();
        assert!(header.contains("| phase | categories |"), "{header}");
        let line = table.lines().nth(2).unwrap();
        assert!(line.contains("| - | rust, backend |"), "{line}");
    }

    #[test]
    fn the_template_documents_exactly_the_teammate_fields() {
        let front = TEMPLATE
            .strip_prefix("---\n")
            .unwrap()
            .split("\n---\n")
            .next()
            .unwrap();
        let documented: serde_json::Map<String, serde_json::Value> =
            horch_marketplace::yaml::from_str(front).unwrap();
        let actual = serde_json::to_value(Teammate {
            fallbacks: vec![String::new()],
            system_prompt: Some(String::new()),
            compact_window: Some(1),
            compact_at: Some(1),
            offer_when: vec![String::new()],
            skills_when: [(String::new(), vec![])].into(),
            skill_links: [(String::new(), Default::default())].into(),
            requires: vec![horch_core::roster::Requirement::Xcode],
            categories: vec![horch_core::skill_graph::Category::General],
            hooks: horch_marketplace::yaml::from_str("turn_end: []").unwrap(),
            ..Teammate::default()
        })
        .unwrap();
        let actual = actual.as_object().unwrap();

        let mut documented: Vec<String> = documented.keys().map(|k| k.to_string()).collect();
        let mut actual: Vec<String> = actual.keys().map(|k| k.to_string()).collect();
        documented.sort();
        actual.sort();
        assert_eq!(
            documented, actual,
            "_template.md and struct Teammate disagree about the field list"
        );
    }

    #[test]
    fn the_matrix_shows_explicit_effort_and_known_prices() {
        let roster = Roster::builtin().unwrap();
        let row = |name: &str| super::matrix_row(roster.require(name).unwrap());
        let backend = row("backend-developer");
        assert_eq!(
            (backend.effort.as_str(), backend.effort_is_explicit),
            ("medium", true)
        );
        assert_eq!(
            (backend.price_in, backend.price_out),
            (Some(4.0), Some(20.0))
        );
        assert_eq!(row("codex-sol").effort, "medium");
        assert_eq!(row("opencode-pickle").effort, "n/a");
        assert_eq!(row("opencode-pickle").price_in, Some(0.0));
        assert_eq!(row("pi").effort, "low");
        assert_eq!(row("prime").model, "anthropic/claude-opus-5-5");
        assert_eq!(row("prime").price_in, Some(4.0));
        for name in roster.names() {
            let t = roster.get(name).unwrap();
            if t.agent == horch_core::harness::HarnessKind::Codex && t.offered {
                assert!(row(name).effort_is_explicit, "{name}");
            }
        }
    }

    #[test]
    fn the_matrix_shows_skill_fields_and_the_offer_gate() {
        let t = Teammate {
            name: "ue-dev".into(),
            agent: horch_core::harness::HarnessKind::Claude,
            skills: vec!["unreal-cpp".into()],
            available_skills: vec!["unreal-niagara".into()],
            operator_skills: Some(horch_core::roster::OperatorSkills {
                dir: "~/.xcode-skills/".into(),
                names: vec!["swiftui-expert".into()],
            }),
            offer_when: vec!["*.uproject".into(), "*.xcodeproj".into()],
            requires: vec![horch_core::roster::Requirement::Xcode],
            ..Teammate::default()
        };
        let row = super::matrix_row(&t);
        assert_eq!(row.available_skills, ["unreal-niagara"]);
        assert_eq!(row.operator_skills, ["~/.xcode-skills/swiftui-expert"]);
        assert_eq!(row.offer_when, ["*.uproject", "*.xcodeproj"]);
        assert_eq!(row.requires, ["xcode"]);
        let json = serde_json::to_value(&row).unwrap();
        for key in [
            "available_skills",
            "operator_skills",
            "offer_when",
            "requires",
        ] {
            assert!(json.get(key).is_some(), "{key}");
        }
        let table = super::matrix_table(&[row]);
        let line = table.lines().nth(2).unwrap();
        assert!(
            line.contains(
                "| unreal-cpp, operator:~/.xcode-skills/swiftui-expert | unreal-niagara |"
            ),
            "{line}"
        );
        assert!(
            line.contains("offer when *.uproject or *.xcodeproj, requires xcode"),
            "{line}"
        );
        let header = table.lines().next().unwrap();
        assert_eq!(header.matches('|').count(), line.matches('|').count());
    }

    #[test]
    fn the_matrix_notes_and_price_cells_render_exactly() {
        let row = |price: Option<(f64, f64)>| super::MatrixRow {
            name: "t".into(),
            agent: "codex".into(),
            model: "m".into(),
            effort: "inherits config.toml".into(),
            effort_is_explicit: false,
            phase: "-".into(),
            categories: vec![],
            skills: vec![],
            plugin_skills: vec![],
            available_skills: vec![],
            operator_skills: vec![],
            offer_when: vec!["a".into(), "b".into()],
            requires: vec!["xcode".into(), "git".into()],
            offered: false,
            generic: true,
            trains_on_input: true,
            price_in: price.map(|p| p.0),
            price_out: price.map(|p| p.1),
            locality: None,
        };
        let table = super::matrix_table(&[row(Some((1.5, 7.0))), row(None)]);
        let lines: Vec<&str> = table.lines().skip(2).collect();
        let notes = "not offered, generic, trains on input, effort unset, offer when a or b, requires xcode, git";
        assert_eq!(
            lines[0],
            format!("| t | codex | m | inherits config.toml | - | - | - | - | 1.5 / 7 | {notes} |")
        );
        assert_eq!(
            lines[1],
            format!("| t | codex | m | inherits config.toml | - | - | - | - | unknown | {notes} |")
        );
        let mut plain = row(None);
        plain.offered = true;
        plain.generic = false;
        plain.trains_on_input = false;
        plain.effort_is_explicit = true;
        plain.offer_when.clear();
        plain.requires.clear();
        let table = super::matrix_table(&[plain]);
        assert!(table.lines().nth(2).unwrap().ends_with("| unknown |  |"));
    }

    #[test]
    fn the_template_scaffolds_a_loadable_teammate() {
        let text = TEMPLATE.replace("name: my-teammate", "name: scratch");
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("scratch.md"), text).unwrap();
        let mut roster = Roster::builtin().unwrap();
        roster
            .overlay(dir.path())
            .expect("template must load as a teammate");
        assert_eq!(roster.require("scratch").unwrap().name, "scratch");
    }

    #[test]
    fn rule_5_teammate_list_and_matrix_show_measured_local_or_remote_for_pi() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let agent = home.join(".pi/agent");
        std::fs::create_dir_all(&agent).unwrap();
        std::fs::write(
            agent.join("models.json"),
            serde_json::json!({
                "providers": {
                    "localbox": {
                        "baseUrl": "http://127.0.0.1:11434/v1",
                        "apiKey": "dummy",
                        "models": [{"id": "m1"}]
                    },
                    "cloudbox": {
                        "baseUrl": "https://api.example.invalid/v1",
                        "apiKey": "$KEY",
                        "models": [{"id": "m2"}]
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(
            agent.join("settings.json"),
            r#"{"defaultProvider":"localbox","defaultModel":"m1"}"#,
        )
        .unwrap();
        let env = horch_core::runtime::MapEnv::new(tmp.path())
            .with("HOME", &home.to_string_lossy())
            .with("HORCH_PI_BIN", &tmp.path().join("no-pi").to_string_lossy());
        let ctx = horch_core::runtime::RuntimeContext::from_env(&env).unwrap();
        let roster = Roster::load_layered(Some(&home), None, None).unwrap();

        let text = super::roster_text(&ctx, &roster);
        assert!(text.contains("localbox/m1 (local)"), "{text}");
        let row = super::matrix_row_in(&ctx, roster.require("pi").unwrap());
        assert_eq!(row.model, "localbox/m1");
        assert_eq!(row.locality.as_deref(), Some("local"));
        assert!(super::row_notes(&row).contains(&"local".to_string()));

        std::fs::write(
            agent.join("settings.json"),
            r#"{"defaultProvider":"cloudbox","defaultModel":"m2"}"#,
        )
        .unwrap();
        let text_remote = super::roster_text(&ctx, &roster);
        assert!(
            text_remote.contains("cloudbox/m2 (remote)"),
            "{text_remote}"
        );
        let row_remote = super::matrix_row_in(&ctx, roster.require("pi").unwrap());
        assert_eq!(row_remote.locality.as_deref(), Some("remote"));
        assert!(super::row_notes(&row_remote).contains(&"remote".to_string()));
    }
}

#[derive(clap::Subcommand)]
pub enum TeammatesCommand {
    /// Rank the teammates that can take a task text: eligible, then related,
    /// then the generic fallbacks, a count of the teammates left out, and the
    /// skill hits of the same text. Local and deterministic.
    Search(SearchArgs),
}

#[derive(clap::Args)]
pub struct SearchArgs {
    text: String,
    /// Add the text of this ticket file to the query.
    #[arg(long, value_name = "TICKET")]
    file: Option<PathBuf>,
    /// Offer the teammates for this folder. Default: the project folder.
    #[arg(long, value_name = "DIR")]
    project: Option<PathBuf>,
    /// The number of teammates to print. Default: 5.
    #[arg(long, value_name = "N")]
    limit: Option<usize>,
    #[command(flatten)]
    from: GraphSources,
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct SearchView<'a> {
    teammates: &'a [TeammateHit],
    fallbacks: &'a [TeammateHit],
    left_out: Option<LeftOut>,
    skills: &'a [SkillHit],
    start_together: &'a [String],
}

const START_TOGETHER_LINE: &str = "Start each candidate for which you can name its part of the \
    work: write 1 ticket for each part, then spawn what horch ledger plan-workers names.";

pub fn run(ctx: &RuntimeContext, command: TeammatesCommand) -> Result<()> {
    match command {
        TeammatesCommand::Search(args) => search(ctx, &args),
    }
}

fn search(ctx: &RuntimeContext, args: &SearchArgs) -> Result<()> {
    let ticket = read_ticket(args)?;
    let mut request = ticket_request(&args.text, ticket.as_deref());
    request.eligibility = true;
    request.project = project_facts(ctx, args.project.as_deref());
    if let Some(limit) = args.limit {
        request.teammate_limit = limit;
    }
    let inputs = skillscmd::graph_inputs(ctx, &args.from)?;
    let searcher = Searcher::new(&inputs);
    let response = searcher.search(&request)?;
    skillscmd::warn_problems(&response);
    if args.json {
        let view = SearchView {
            teammates: &response.teammates,
            fallbacks: &response.fallbacks,
            left_out: response.left_out,
            skills: &response.skills,
            start_together: &response.start_together,
        };
        output::println(&serde_json::to_string_pretty(&view)?);
    } else {
        print_search(&response);
        let named = skills_to_name(&searcher, &request, &response)?;
        output::println(&skills_line(&named));
    }
    let search = NewSearch {
        caller: &Caller::of(ctx),
        kind: SearchKind::Teammate,
        source: SearchSource::TeammatesSearch,
        query: &request.query,
        hits: &offered_teammates(&response),
        at: &horch_core::clock::now_stamp(),
    };
    skillscmd::record_search(ctx, &args.from, &search);
    Ok(())
}

fn skills_line(named: &[String]) -> String {
    let ids = if named.is_empty() {
        "none".to_owned()
    } else {
        named.join(", ")
    };
    format!("Skills to name in the tickets: {ids}.")
}

fn print_start_together(response: &SearchResponse) {
    let set: Vec<&TeammateHit> = response
        .start_together
        .iter()
        .filter_map(|name| response.teammates.iter().find(|h| &h.name == name))
        .collect();
    let hits: Vec<_> = set
        .iter()
        .map(|h| (h.name.as_str(), h.score, h.reason.as_str()))
        .collect();
    skillscmd::print_hits("Candidates to start together", &hits);
    if hits.len() >= 2 {
        output::println(START_TOGETHER_LINE);
    }
}

fn read_ticket(args: &SearchArgs) -> Result<Option<String>> {
    let Some(file) = &args.file else {
        return Ok(None);
    };
    let ticket = std::fs::read_to_string(file)
        .with_context(|| format!("reading the ticket {}", file.display()))?;
    Ok(Some(ticket))
}

fn ticket_request(text: &str, ticket: Option<&str>) -> SearchRequest {
    let Some(ticket) = ticket else {
        return SearchRequest::new(text);
    };
    let mut request = SearchRequest::new(&format!("{text}\n{}", ticket_query(ticket)));
    request.work_kind = ticket_facts(ticket).kind;
    request
}

fn project_facts(ctx: &RuntimeContext, given: Option<&Path>) -> Option<ProjectFacts> {
    let dir = match given {
        Some(dir) => dir.to_path_buf(),
        None => match ctx.paths.project() {
            Ok(dir) => dir,
            Err(e) => {
                eprintln!("warning: no project folder: {e:#}; every teammate is offered");
                return None;
            }
        },
    };
    match std::fs::read_dir(&dir) {
        Ok(_) => Some(horch::project::project_facts(&dir)),
        Err(e) => {
            eprintln!(
                "warning: cannot read the project folder {}: {e}; every teammate is offered",
                dir.display()
            );
            None
        }
    }
}

fn print_search(response: &SearchResponse) {
    let reasons: Vec<String> = response
        .teammates
        .iter()
        .map(|h| match h.class {
            Some(class) => format!("{}; {}", class.as_str(), h.reason),
            None => h.reason.clone(),
        })
        .collect();
    let teammates: Vec<_> = response
        .teammates
        .iter()
        .zip(&reasons)
        .map(|(h, reason)| (h.name.as_str(), h.score, reason.as_str()))
        .collect();
    skillscmd::print_hits("teammates", &teammates);
    print_start_together(response);
    let fallbacks: Vec<_> = response
        .fallbacks
        .iter()
        .map(|h| (h.name.as_str(), h.score, h.reason.as_str()))
        .collect();
    skillscmd::print_hits("fallbacks", &fallbacks);
    if let Some(left_out) = response.left_out {
        output::println(&format!(
            "{} teammates left out: {}",
            left_out.count,
            left_out.reason.as_str()
        ));
    }
    skillscmd::print_skill_hits(&response.skills);
}
