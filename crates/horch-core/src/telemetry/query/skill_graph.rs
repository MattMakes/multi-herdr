use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::clock::civil::{DateTime, Duration, Utc};
use anyhow::{Context, Result};
use serde::Serialize;

use super::TimeWindow;
use crate::clock;
use crate::execution::legacy::Record;
use crate::roster::teammate::LinkWhenPredicate;
use crate::skill_graph::graph::{GraphState, LinkType, Origin, SkillNode, Strength, TeammateLink};
use crate::skill_graph::schema::{
    skill_node, teammate_node, Category, Finding, LinkClass, Scene, SceneType, Severity,
    SkillEdgeType, SkillKind, Step, Topic, Trigger,
};
use crate::skill_graph::{build_gap_report, GapEntry, SkillGraph, TelemetrySummary};
use crate::taskledger::model::{SearchFollowVia, SearchKind, SkillStepReport};
use crate::taskledger::searches::{
    list_searches, SearchHit, SearchRecord, FOLLOW_UP_WINDOW_MINUTES,
};
use crate::taskledger::status::{skill_step_row, SKILL_STEP_COLUMNS};
use crate::taskledger::Store;
use crate::telemetry::cursor::{poll_lines_until, Cursor, SkillLoadTail};
use crate::telemetry::invocations::{Invocation, InvocationOutcome};
use crate::telemetry::readers::{self, claude_subagent_files, Located};
use crate::telemetry::skill_loads::SkillLoadRecord;
use crate::telemetry::transcripts::ClaudeTranscripts;
use crate::usage::{Locations, SkillLines, SkillLoad};

pub const LOW_USAGE_SESSIONS: u64 = 3;
pub const LOW_USAGE_RATE: f64 = 0.25;
pub const LOW_USAGE: &str = "low_usage";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadSource {
    SkillsRead,
    Transcript,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeasuredLoad {
    pub id: String,
    pub ts: String,
    pub skill: String,
    pub source: LoadSource,
    pub role: Option<String>,
    pub task_id: Option<String>,
    pub record_id: Option<String>,
}

pub fn plain_skill(skill: &str) -> &str {
    skill.strip_prefix("horch:").unwrap_or(skill)
}

impl MeasuredLoad {
    pub fn from_cli(id: String, row: SkillLoadRecord) -> MeasuredLoad {
        MeasuredLoad {
            id,
            skill: plain_skill(&row.skill).to_owned(),
            ts: row.ts,
            source: LoadSource::SkillsRead,
            role: row.role,
            task_id: row.task_id,
            record_id: None,
        }
    }

    pub fn from_transcript(record: &Record, n: usize, load: &SkillLoad) -> MeasuredLoad {
        MeasuredLoad {
            id: format!("{}#{n}", record.record_id),
            ts: load.ts.clone(),
            skill: plain_skill(&load.skill).to_owned(),
            source: LoadSource::Transcript,
            role: Some(record.role.clone()),
            task_id: record.task_id.clone(),
            record_id: Some(record.record_id.clone()),
        }
    }
}

pub fn read_cli_loads(state_root: &Path) -> Vec<MeasuredLoad> {
    let mut tail = SkillLoadTail::default();
    tail.tick(state_root);
    tail.loads()
}

type Stamp = (u64, Option<SystemTime>);

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

#[derive(Debug)]
struct CachedSession {
    session_id: Option<String>,
    updated_at: String,
    main: Option<(PathBuf, Option<Stamp>)>,
    files: Vec<TailedTranscript>,
    loads: Vec<MeasuredLoad>,
}

impl CachedSession {
    fn missing(r: &Record) -> CachedSession {
        CachedSession {
            session_id: r.session_id.clone(),
            updated_at: r.updated_at.clone(),
            main: None,
            files: Vec::new(),
            loads: Vec::new(),
        }
    }

    fn is_session_of(&self, r: &Record) -> bool {
        self.session_id == r.session_id
    }

    fn is_current(&self, r: &Record) -> bool {
        self.is_session_of(r)
            && match &self.main {
                Some((path, at)) => stamp(path) == *at,
                None => self.updated_at == r.updated_at,
            }
    }

    fn known_files(&self, r: &Record) -> Option<Vec<PathBuf>> {
        let (main, _) = self.main.as_ref().filter(|(path, _)| path.is_file())?;
        let subagents = match r.agent.as_str() {
            "claude" => claude_subagent_files(main),
            _ => Vec::new(),
        };
        Some(std::iter::once(main.clone()).chain(subagents).collect())
    }

    fn follow(&mut self, r: &Record, paths: Vec<PathBuf>) {
        self.updated_at.clone_from(&r.updated_at);
        self.main = paths.first().map(|path| (path.clone(), stamp(path)));
        let mut known = std::mem::take(&mut self.files);
        for path in paths {
            let at = known.iter().position(|file| file.path == path);
            let mut file = at.map_or_else(|| TailedTranscript::at(path), |at| known.remove(at));
            file.read_new_lines(&r.agent);
            self.files.push(file);
        }
        self.loads = (self.files.iter().flat_map(|file| &file.loads).enumerate())
            .map(|(n, load)| MeasuredLoad::from_transcript(r, n, load))
            .collect();
    }
}

#[derive(Debug)]
struct TailedTranscript {
    path: PathBuf,
    cursor: Cursor,
    lines: SkillLines,
    loads: Vec<SkillLoad>,
}

impl TailedTranscript {
    fn at(path: PathBuf) -> TailedTranscript {
        TailedTranscript {
            path,
            cursor: Cursor::default(),
            lines: SkillLines::default(),
            loads: Vec::new(),
        }
    }

    fn read_new_lines(&mut self, agent: &str) {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return;
        };
        if self.cursor.starts_over(&self.path, &meta) {
            *self = TailedTranscript::at(std::mem::take(&mut self.path));
        }
        let (lines, loads) = (&mut self.lines, &mut self.loads);
        let _ = poll_lines_until(&self.path, &mut self.cursor, |_, _, line| {
            loads.extend(lines.read(agent, line));
            true
        });
    }
}

#[derive(Debug, Default)]
pub struct TranscriptLoads {
    sessions: HashMap<String, CachedSession>,
    claude: ClaudeTranscripts,
}

impl TranscriptLoads {
    pub fn refresh(&mut self, loc: &Locations, records: &[Record]) -> Vec<MeasuredLoad> {
        let ids: HashSet<&str> = records.iter().map(|r| r.record_id.as_str()).collect();
        self.sessions.retain(|id, _| ids.contains(id.as_str()));
        let mut indexed = false;
        for r in records {
            let current = (self.sessions.get(&r.record_id)).is_some_and(|c| c.is_current(r));
            if current {
                continue;
            }
            if !std::mem::replace(&mut indexed, true) {
                self.claude.refresh(&loc.claude_projects);
            }
            let known = (self.sessions.remove(&r.record_id)).filter(|c| c.is_session_of(r));
            let mut session = known.unwrap_or_else(|| CachedSession::missing(r));
            let paths = session.known_files(r);
            session.follow(r, paths.unwrap_or_else(|| self.locate(loc, r)));
            self.sessions.insert(r.record_id.clone(), session);
        }
        (self.sessions.values())
            .flat_map(|c| c.loads.iter().cloned())
            .collect()
    }

    fn locate(&self, loc: &Locations, r: &Record) -> Vec<PathBuf> {
        let Some(session) = r.session_id.as_deref().filter(|id| !id.is_empty()) else {
            return Vec::new();
        };
        let located = match r.agent.as_str() {
            "claude" => {
                let main = self.claude.find(session).map(Path::to_path_buf);
                readers::located_claude(loc, session, main)
            }
            "codex" | "pi" | "prime" => readers::locate(loc, &r.agent, session),
            _ => return Vec::new(),
        };
        match located {
            Ok(Located::Files(files)) => files,
            Ok(Located::OpenCode(_)) | Err(_) => Vec::new(),
        }
    }
}

fn open_ledger_with(ledger_db: &Path, table: &str) -> Result<Option<Store>> {
    if !ledger_db.is_file() {
        return Ok(None);
    }
    let store = Store::open_read_only(ledger_db)?;
    let has_table: bool = store
        .conn()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [table],
            |r| r.get(0),
        )
        .context("reading the task ledger tables")?;
    Ok(has_table.then_some(store))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchesMark {
    newest: i64,
    followed: i64,
}

pub fn searches_mark(conn: &rusqlite::Connection) -> Result<SearchesMark> {
    let sql = "SELECT (SELECT coalesce(max(search_id), 0) FROM searches),
                      (SELECT count(followed_at) FROM search_hits)";
    conn.query_row(sql, [], |r| {
        Ok(SearchesMark {
            newest: r.get(0)?,
            followed: r.get(1)?,
        })
    })
    .context("reading how many searches are recorded")
}

pub fn read_searches(ledger_db: &Path) -> Result<Vec<SearchRecord>> {
    match open_ledger_with(ledger_db, "searches")? {
        Some(store) => list_searches(store.conn(), None).context("reading the recorded searches"),
        None => Ok(Vec::new()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SearchOffers {
    pub offered: u64,
    pub followed: u64,
}

pub fn search_offers(
    searches: &[SearchRecord],
    telemetry: &SkillTelemetry,
    invocations: &[Invocation],
    (kind, result_id): (SearchKind, &str),
    window: &TimeWindow,
) -> SearchOffers {
    let mut offering: Vec<SearchRecord> = searches
        .iter()
        .filter(|s| s.kind == kind.as_str() && s.hits.iter().any(|h| h.result_id == result_id))
        .cloned()
        .collect();
    enrich_follow_ups(&mut offering, telemetry, invocations);
    let hits: Vec<&SearchHit> = offering
        .iter()
        .filter(|s| in_window(&s.at, window))
        .flat_map(|s| s.hits.iter().filter(|h| h.result_id == result_id))
        .collect();
    SearchOffers {
        offered: hits.len() as u64,
        followed: hits.iter().filter(|h| h.followed_at.is_some()).count() as u64,
    }
}

pub fn enrich_follow_ups(
    searches: &mut [SearchRecord],
    telemetry: &SkillTelemetry,
    invocations: &[Invocation],
) {
    for load in &telemetry.loads {
        let Some(at) = clock::parse(&load.ts) else {
            continue;
        };
        let offer = latest_offer(searches, at, |search, hit| {
            search.kind == SearchKind::Skill.as_str()
                && hit.result_id == load.skill
                && loaded_by_searcher(load, search)
        });
        let via = match load.source {
            LoadSource::SkillsRead => Some(SearchFollowVia::SkillsRead),
            LoadSource::Transcript => None,
        };
        mark_followed(offer, at, via);
    }
    let mut spawned: Vec<(DateTime<Utc>, &Invocation)> = invocations
        .iter()
        .filter(|i| started_a_worker(i.outcome))
        .filter_map(|i| Some((clock::parse(&i.ts)?, i)))
        .collect();
    spawned.sort_by_key(|(at, i)| (*at, i.invocation_id.as_str()));
    for (at, invocation) in spawned {
        let offer = latest_offer(searches, at, |search, hit| {
            search.kind == SearchKind::Teammate.as_str()
                && names_teammate(invocation, &hit.result_id)
                && spawned_for_search(invocation, at, search)
        });
        mark_followed(offer, at, Some(SearchFollowVia::WorkerSpawned));
    }
}

fn latest_offer(
    searches: &mut [SearchRecord],
    at: DateTime<Utc>,
    offers: impl Fn(&SearchRecord, &SearchHit) -> bool,
) -> Option<&mut SearchHit> {
    let latest = searches
        .iter()
        .enumerate()
        .filter_map(|(index, search)| {
            let searched_at = clock::parse(&search.at).filter(|t| *t <= at)?;
            let hit = search.hits.iter().position(|hit| offers(search, hit))?;
            Some(((searched_at, search.search_id), index, hit))
        })
        .max_by_key(|(order, _, _)| *order);
    let (_, index, hit) = latest?;
    Some(&mut searches[index].hits[hit])
}

fn mark_followed(hit: Option<&mut SearchHit>, at: DateTime<Utc>, via: Option<SearchFollowVia>) {
    if let Some(hit) = hit.filter(|hit| hit.followed_at.is_none()) {
        hit.followed_at = Some(clock::stamp(at));
        hit.followed_via = via.map(|via| via.as_str().to_owned());
    }
}

fn loaded_by_searcher(load: &MeasuredLoad, search: &SearchRecord) -> bool {
    load.task_id.is_some() && load.task_id == search.task_id && load.role == search.role
}

fn started_a_worker(outcome: InvocationOutcome) -> bool {
    matches!(
        outcome,
        InvocationOutcome::Spawned | InvocationOutcome::Substituted
    )
}

fn names_teammate(invocation: &Invocation, teammate: &str) -> bool {
    invocation.requested == teammate || invocation.ran_as.as_deref() == Some(teammate)
}

fn spawned_for_search(invocation: &Invocation, at: DateTime<Utc>, search: &SearchRecord) -> bool {
    let in_time = clock::parse(&search.at)
        .is_some_and(|searched_at| at - searched_at <= Duration::minutes(FOLLOW_UP_WINDOW_MINUTES));
    let same_scope = match &search.run_slug {
        Some(run) => invocation.run.as_ref() == Some(run),
        None => search.workspace.is_some() && invocation.workspace == search.workspace,
    };
    in_time && same_scope
}

pub fn read_step_reports(ledger_db: &Path) -> Result<Vec<SkillStepReport>> {
    let Some(store) = open_ledger_with(ledger_db, "skill_steps")? else {
        return Ok(Vec::new());
    };
    let conn = store.conn();
    let mut stmt = conn.prepare(&format!(
        "SELECT {SKILL_STEP_COLUMNS} FROM skill_steps ORDER BY id"
    ))?;
    let rows = stmt
        .query_map([], skill_step_row)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .context("reading the skill step reports")?;
    Ok(rows)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRef {
    pub record_id: String,
    pub teammate: String,
    pub role: String,
    pub task_id: Option<String>,
    pub start: DateTime<Utc>,
    pub end: Option<DateTime<Utc>>,
}

impl SessionRef {
    fn of(r: &Record) -> Option<SessionRef> {
        let last = r.finished_at.as_deref().unwrap_or(&r.updated_at);
        Some(SessionRef {
            record_id: r.record_id.clone(),
            teammate: r.tier.clone(),
            role: r.role.clone(),
            task_id: r.task_id.clone(),
            start: clock::parse(&r.created_at)?,
            end: clock::parse(last),
        })
    }

    fn overlaps(&self, w: &TimeWindow) -> bool {
        self.start < w.to && self.end.is_none_or(|end| end >= w.from)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SkillTelemetry {
    pub sessions: Vec<SessionRef>,
    pub loads: Vec<MeasuredLoad>,
    pub sources: BTreeSet<LoadSource>,
    owners: Vec<Option<usize>>,
}

impl SkillTelemetry {
    pub fn new(
        records: &[Record],
        loads: impl IntoIterator<Item = MeasuredLoad>,
        sources: &[LoadSource],
    ) -> SkillTelemetry {
        let mut sessions: Vec<SessionRef> = records.iter().filter_map(SessionRef::of).collect();
        sessions.sort_by(|a, b| (a.start, &a.record_id).cmp(&(b.start, &b.record_id)));
        let by_id: BTreeMap<String, MeasuredLoad> =
            loads.into_iter().map(|l| (l.id.clone(), l)).collect();
        let mut loads: Vec<MeasuredLoad> = by_id.into_values().collect();
        loads.sort_by(|a, b| (&a.ts, &a.id).cmp(&(&b.ts, &b.id)));
        let index = SessionIndex::new(&sessions);
        let owners = loads.iter().map(|l| index.owner_of(l)).collect();
        SkillTelemetry {
            sessions,
            loads,
            sources: sources.iter().copied().collect(),
            owners,
        }
    }

    pub fn loads_of<'a>(&'a self, record_id: &'a str) -> impl Iterator<Item = &'a MeasuredLoad> {
        (self.loads.iter().zip(&self.owners))
            .filter(move |(_, o)| o.is_some_and(|i| self.sessions[i].record_id == record_id))
            .map(|(l, _)| l)
    }

    fn sources(&self) -> Vec<LoadSource> {
        self.sources.iter().copied().collect()
    }
}

struct SessionIndex<'s> {
    sessions: &'s [SessionRef],
    by_record: HashMap<&'s str, usize>,
    by_role: HashMap<&'s str, Vec<usize>>,
}

impl<'s> SessionIndex<'s> {
    fn new(sessions_by_start: &'s [SessionRef]) -> SessionIndex<'s> {
        let mut index = SessionIndex {
            sessions: sessions_by_start,
            by_record: HashMap::new(),
            by_role: HashMap::new(),
        };
        for (i, s) in sessions_by_start.iter().enumerate() {
            index.by_record.entry(&s.record_id).or_insert(i);
            index.by_role.entry(&s.role).or_default().push(i);
        }
        index
    }

    fn owner_of(&self, load: &MeasuredLoad) -> Option<usize> {
        if let Some(id) = &load.record_id {
            return self.by_record.get(id.as_str()).copied();
        }
        let ts = clock::parse(&load.ts)?;
        let of_role = self.by_role.get(load.role.as_deref()?)?;
        let started = of_role.partition_point(|&i| self.sessions[i].start <= ts);
        of_role[..started].last().copied()
    }
}

fn in_window(ts: &str, w: &TimeWindow) -> bool {
    clock::parse(ts).is_some_and(|t| t >= w.from && t < w.to)
}

fn rate(part: u64, whole: u64) -> Option<f64> {
    (whole > 0).then_some(part as f64 / whole as f64)
}

struct Measured<'t> {
    sessions: Vec<usize>,
    loaded: BTreeMap<usize, BTreeSet<&'t str>>,
    tasks: BTreeMap<&'t str, BTreeSet<&'t str>>,
    counts: BTreeMap<String, u64>,
    loads: u64,
}

impl<'t> Measured<'t> {
    fn of(tel: &'t SkillTelemetry, w: &TimeWindow) -> Measured<'t> {
        let sessions = (0..tel.sessions.len())
            .filter(|&i| tel.sessions[i].overlaps(w))
            .collect();
        let mut m = Measured {
            sessions,
            loaded: BTreeMap::new(),
            tasks: BTreeMap::new(),
            counts: BTreeMap::new(),
            loads: 0,
        };
        for (load, owner) in tel.loads.iter().zip(&tel.owners) {
            if in_window(&load.ts, w) {
                m.add(tel, load, *owner);
            }
        }
        m
    }

    fn add(&mut self, tel: &'t SkillTelemetry, load: &'t MeasuredLoad, owner: Option<usize>) {
        self.loads += 1;
        *self.counts.entry(load.skill.clone()).or_default() += 1;
        let session = owner.map(|i| &tel.sessions[i]);
        if let Some(i) = owner {
            self.loaded.entry(i).or_default().insert(&load.skill);
        }
        let task = (load.task_id.as_deref()).or(session.and_then(|s| s.task_id.as_deref()));
        if let Some(task) = task {
            self.tasks.entry(&load.skill).or_default().insert(task);
        }
    }

    fn link(&self, tel: &SkillTelemetry, teammate: &str, skill: &str) -> LoadRate {
        let eligible: Vec<usize> = (self.sessions.iter().copied())
            .filter(|&i| tel.sessions[i].teammate == teammate)
            .collect();
        let count = (eligible.iter())
            .filter(|i| self.loaded.get(i).is_some_and(|s| s.contains(skill)))
            .count() as u64;
        LoadRate {
            load_count: count,
            eligible_sessions: eligible.len() as u64,
            load_rate: rate(count, eligible.len() as u64),
        }
    }

    fn sessions_of(&self, tel: &SkillTelemetry, teammate: &str) -> u64 {
        (self.sessions.iter())
            .filter(|&&i| tel.sessions[i].teammate == teammate)
            .count() as u64
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LoadRate {
    pub load_count: u64,
    pub eligible_sessions: u64,
    pub load_rate: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DigestStatus {
    Fresh,
    Stale,
    Missing,
}

impl DigestStatus {
    fn of(state: GraphState) -> DigestStatus {
        match state {
            GraphState::Fresh => DigestStatus::Fresh,
            GraphState::Stale => DigestStatus::Stale,
            GraphState::Missing | GraphState::Invalid => DigestStatus::Missing,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinkView {
    pub teammate: String,
    pub skill: String,
    pub link_type: LinkType,
    pub strength: Strength,
    pub class: LinkClass,
    pub when: Vec<LinkWhenPredicate>,
    #[serde(flatten)]
    pub rate: LoadRate,
}

impl LinkView {
    fn of(link: &TeammateLink, rate: LoadRate) -> LinkView {
        LinkView {
            teammate: link.teammate.clone(),
            skill: link.skill.clone(),
            link_type: link.link_type,
            strength: link.link_type.strength(),
            class: link.class,
            when: link.when.clone(),
            rate,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillSummary {
    pub id: String,
    pub kind: Option<SkillKind>,
    pub intent: Option<String>,
    pub category: Option<Category>,
    pub digest: DigestStatus,
}

impl SkillSummary {
    fn of(node: &SkillNode) -> SkillSummary {
        SkillSummary {
            id: node.id.clone(),
            kind: node.logic.as_ref().map(|l| l.kind),
            intent: node.logic.as_ref().map(|l| l.intent.clone()),
            category: node.logic.as_ref().map(|l| l.category()),
            digest: DigestStatus::of(node.state),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GapRow {
    pub severity: Severity,
    pub kind: String,
    pub node: String,
    pub origin: Origin,
    pub impact: u64,
    pub detail: String,
    pub teammate: Option<String>,
    pub skill: Option<String>,
}

impl GapRow {
    fn of(entry: GapEntry) -> GapRow {
        let teammate = entry.node.strip_prefix("teammate:").map(str::to_owned);
        let skill = (entry.node.strip_prefix("skill:"))
            .map(|rest| rest.split('#').next().unwrap_or(rest).to_owned());
        GapRow {
            severity: entry.severity,
            kind: entry.kind.as_str().to_owned(),
            node: entry.node,
            origin: entry.origin,
            impact: entry.impact,
            detail: entry.detail,
            teammate,
            skill,
        }
    }

    fn rank(&self) -> (Severity, Reverse<u64>, &str, &str, &str) {
        (
            self.severity,
            Reverse(self.impact),
            &self.kind,
            &self.node,
            &self.detail,
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GapCounts {
    pub high: u64,
    pub medium: u64,
    pub low: u64,
}

impl GapCounts {
    fn of(rows: &[GapRow]) -> GapCounts {
        let count = |s: Severity| rows.iter().filter(|g| g.severity == s).count() as u64;
        GapCounts {
            high: count(Severity::High),
            medium: count(Severity::Medium),
            low: count(Severity::Low),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SummaryView {
    pub teammates: u64,
    pub skills: u64,
    pub links: u64,
    pub strong: u64,
    pub weak: u64,
    pub fresh: u64,
    pub stale: u64,
    pub missing: u64,
    pub gaps: GapCounts,
    pub sessions: u64,
    pub loads: u64,
    pub step_reports: u64,
    pub load_sources: Vec<LoadSource>,
    pub teammate_names: Vec<String>,
    pub skill_ids: Vec<String>,
}

pub fn summary(
    graph: &SkillGraph,
    tel: &SkillTelemetry,
    steps: &[SkillStepReport],
    w: &TimeWindow,
) -> SummaryView {
    let m = Measured::of(tel, w);
    let strength = |s: Strength| {
        (graph.links.iter())
            .filter(|l| l.link_type.strength() == s)
            .count() as u64
    };
    let digest = |d: DigestStatus| {
        (graph.skills.values())
            .filter(|n| DigestStatus::of(n.state) == d)
            .count() as u64
    };
    SummaryView {
        teammates: graph.teammates.len() as u64,
        skills: graph.skills.len() as u64,
        links: graph.links.len() as u64,
        strong: strength(Strength::Strong),
        weak: strength(Strength::Weak),
        fresh: digest(DigestStatus::Fresh),
        stale: digest(DigestStatus::Stale),
        missing: digest(DigestStatus::Missing),
        gaps: GapCounts::of(&all_gaps(graph, tel, &m)),
        sessions: m.sessions.len() as u64,
        loads: m.loads,
        step_reports: steps
            .iter()
            .filter(|s| in_window(&s.recorded_at, w))
            .count() as u64,
        load_sources: tel.sources(),
        teammate_names: graph.teammates.keys().cloned().collect(),
        skill_ids: graph.skills.keys().cloned().collect(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TeammateView {
    pub name: String,
    pub categories: Vec<Category>,
    pub sessions: u64,
    pub load_sources: Vec<LoadSource>,
    pub links: Vec<LinkView>,
    pub skills: Vec<SkillSummary>,
    pub findings: Vec<GapRow>,
}

pub fn teammate(
    graph: &SkillGraph,
    tel: &SkillTelemetry,
    name: &str,
    w: &TimeWindow,
) -> Option<TeammateView> {
    let categories = graph.teammates.get(name)?.categories.clone();
    let m = Measured::of(tel, w);
    let links: Vec<LinkView> = graph
        .links_of(name)
        .map(|l| LinkView::of(l, m.link(tel, name, &l.skill)))
        .collect();
    let linked: BTreeSet<&str> = links.iter().map(|l| l.skill.as_str()).collect();
    let skills = (linked.iter())
        .filter_map(|id| graph.skills.get(*id))
        .map(SkillSummary::of)
        .collect();
    let node = teammate_node(name);
    let findings = (all_gaps(graph, tel, &m).into_iter())
        .filter(|g| g.node == node || g.teammate.as_deref() == Some(name))
        .collect();
    Some(TeammateView {
        name: name.to_owned(),
        categories,
        sessions: m.sessions_of(tel, name),
        load_sources: tel.sources(),
        links,
        skills,
        findings,
    })
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct StepRates {
    pub tasks: u64,
    pub done: u64,
    pub skipped: u64,
    pub blocked: u64,
    pub unreported: u64,
    pub done_rate: Option<f64>,
    pub skipped_rate: Option<f64>,
    pub blocked_rate: Option<f64>,
    pub unreported_rate: Option<f64>,
}

impl StepRates {
    fn of<'s>(tasks: &BTreeSet<&str>, statuses: impl Iterator<Item = &'s str>) -> StepRates {
        let mut r = StepRates {
            tasks: tasks.len() as u64,
            ..StepRates::default()
        };
        for status in statuses {
            match status {
                "done" => r.done += 1,
                "skipped" => r.skipped += 1,
                "blocked" => r.blocked += 1,
                _ => {}
            }
        }
        r.unreported = r.tasks.saturating_sub(r.done + r.skipped + r.blocked);
        r.done_rate = rate(r.done, r.tasks);
        r.skipped_rate = rate(r.skipped, r.tasks);
        r.blocked_rate = rate(r.blocked, r.tasks);
        r.unreported_rate = rate(r.unreported, r.tasks);
        r
    }
}

struct StepLedger<'s> {
    tasks: BTreeSet<&'s str>,
    latest: BTreeMap<(&'s str, &'s str), &'s SkillStepReport>,
}

impl<'s> StepLedger<'s> {
    fn of(
        skill: &str,
        loaded: Option<&BTreeSet<&'s str>>,
        steps: &'s [SkillStepReport],
        w: &TimeWindow,
    ) -> StepLedger<'s> {
        let mut tasks: BTreeSet<&str> = loaded.cloned().unwrap_or_default();
        let mut latest: BTreeMap<(&str, &str), &SkillStepReport> = BTreeMap::new();
        let rows = (steps.iter())
            .filter(|s| plain_skill(&s.skill_id) == skill && in_window(&s.recorded_at, w));
        for row in rows {
            tasks.insert(&row.task_id);
            let key = (row.task_id.as_str(), row.step_id.as_str());
            let newer = latest
                .get(&key)
                .is_none_or(|old| old.recorded_at <= row.recorded_at);
            if newer {
                latest.insert(key, row);
            }
        }
        StepLedger { tasks, latest }
    }

    fn rates(&self, step: &str) -> StepRates {
        let statuses = (self.latest.iter())
            .filter(|((task, id), _)| *id == step && self.tasks.contains(task))
            .map(|(_, row)| row.status.as_str());
        StepRates::of(&self.tasks, statuses)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepView {
    #[serde(flatten)]
    pub step: Step,
    pub reports: StepRates,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SceneView {
    pub id: String,
    #[serde(rename = "type")]
    pub scene_type: SceneType,
    pub goal: String,
    pub entry_conditions: Vec<String>,
    pub exit_conditions: Vec<String>,
    pub steps: Vec<StepView>,
}

impl SceneView {
    fn of(scene: &Scene, ledger: &StepLedger) -> SceneView {
        SceneView {
            id: scene.id.clone(),
            scene_type: scene.scene_type,
            goal: scene.goal.clone(),
            entry_conditions: scene.entry_conditions.clone(),
            exit_conditions: scene.exit_conditions.clone(),
            steps: (scene.steps.iter())
                .map(|s| StepView {
                    step: s.clone(),
                    reports: ledger.rates(&s.id),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillEdgeView {
    pub from: String,
    pub to: String,
    #[serde(rename = "type")]
    pub edge_type: SkillEdgeType,
    pub class: LinkClass,
    pub when: Vec<String>,
    pub reason: String,
}

fn edges_from(node: &SkillNode) -> Vec<SkillEdgeView> {
    let Some(logic) = &node.logic else {
        return Vec::new();
    };
    (logic.skill_links.iter())
        .map(|e| SkillEdgeView {
            from: node.id.clone(),
            to: e.target.clone(),
            edge_type: e.edge_type,
            class: e.class.unwrap_or(e.edge_type.default_class()),
            when: e.when.clone(),
            reason: e.reason.clone(),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillView {
    pub id: String,
    pub intent: Option<String>,
    pub kind: Option<SkillKind>,
    pub category: Option<Category>,
    pub digest: DigestStatus,
    pub load_sources: Vec<LoadSource>,
    pub loads: u64,
    pub tasks: u64,
    pub triggers: Vec<Trigger>,
    pub teammates: Vec<LinkView>,
    pub outgoing: Vec<SkillEdgeView>,
    pub incoming: Vec<SkillEdgeView>,
    pub scenes: Vec<SceneView>,
    pub topics: Vec<Topic>,
    pub findings: Vec<Finding>,
}

pub fn skill(
    graph: &SkillGraph,
    tel: &SkillTelemetry,
    steps: &[SkillStepReport],
    id: &str,
    w: &TimeWindow,
) -> Option<SkillView> {
    let node = graph.skills.get(plain_skill(id))?;
    let m = Measured::of(tel, w);
    let ledger = StepLedger::of(&node.id, m.tasks.get(node.id.as_str()), steps, w);
    let logic = node.logic.as_ref();
    let teammates = (graph.links.iter())
        .filter(|l| l.skill == node.id)
        .map(|l| LinkView::of(l, m.link(tel, &l.teammate, &l.skill)))
        .collect();
    let incoming = (graph.skills.values())
        .flat_map(edges_from)
        .filter(|e| e.to == node.id)
        .collect();
    Some(SkillView {
        id: node.id.clone(),
        intent: logic.map(|l| l.intent.clone()),
        kind: logic.map(|l| l.kind),
        category: logic.map(|l| l.category()),
        digest: DigestStatus::of(node.state),
        load_sources: tel.sources(),
        loads: m.counts.get(&node.id).copied().unwrap_or(0),
        tasks: ledger.tasks.len() as u64,
        triggers: logic.map(|l| l.triggers.clone()).unwrap_or_default(),
        teammates,
        outgoing: edges_from(node),
        incoming,
        scenes: (logic.iter())
            .flat_map(|l| l.scenes.iter())
            .map(|s| SceneView::of(s, &ledger))
            .collect(),
        topics: logic.map(|l| l.topics.clone()).unwrap_or_default(),
        findings: logic.map(|l| l.findings.clone()).unwrap_or_default(),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct GapFilter {
    pub window: TimeWindow,
    pub severity: Option<Severity>,
    pub kind: Option<String>,
    pub teammate: Option<String>,
    pub skill: Option<String>,
}

impl GapFilter {
    pub fn all(window: TimeWindow) -> GapFilter {
        GapFilter {
            window,
            severity: None,
            kind: None,
            teammate: None,
            skill: None,
        }
    }

    fn keeps(&self, graph: &SkillGraph, g: &GapRow) -> bool {
        let is = |want: &Option<String>, got: Option<&str>| {
            want.as_deref().is_none_or(|w| got == Some(w))
        };
        self.severity.is_none_or(|s| s == g.severity)
            && is(&self.kind, Some(&g.kind))
            && is(&self.skill, g.skill.as_deref())
            && self
                .teammate
                .as_deref()
                .is_none_or(|t| touches(graph, t, g))
    }
}

fn touches(graph: &SkillGraph, teammate: &str, g: &GapRow) -> bool {
    if g.teammate.is_some() {
        return g.teammate.as_deref() == Some(teammate);
    }
    g.skill.as_deref().is_some_and(|skill| {
        graph
            .links_of(teammate)
            .any(|l| l.skill == skill && l.link_type != LinkType::Blocks)
    })
}

pub fn gaps(graph: &SkillGraph, tel: &SkillTelemetry, filter: &GapFilter) -> Vec<GapRow> {
    let m = Measured::of(tel, &filter.window);
    (all_gaps(graph, tel, &m).into_iter())
        .filter(|g| filter.keeps(graph, g))
        .collect()
}

fn all_gaps(graph: &SkillGraph, tel: &SkillTelemetry, m: &Measured) -> Vec<GapRow> {
    let loads = TelemetrySummary {
        skill_loads: m.counts.clone(),
    };
    let mut rows: Vec<GapRow> = (build_gap_report(graph, Some(&loads)).entries)
        .into_iter()
        .map(GapRow::of)
        .collect();
    rows.extend(low_usage(graph, tel, m));
    rows.sort_by(|a, b| a.rank().cmp(&b.rank()));
    rows
}

fn low_usage(graph: &SkillGraph, tel: &SkillTelemetry, m: &Measured) -> Vec<GapRow> {
    (graph.links.iter())
        .filter(|l| l.link_type.strength() == Strength::Strong)
        .filter_map(|l| {
            let r = m.link(tel, &l.teammate, &l.skill);
            let low = r.eligible_sessions >= LOW_USAGE_SESSIONS
                && r.load_rate.is_some_and(|x| x < LOW_USAGE_RATE);
            low.then(|| GapRow {
                severity: Severity::Low,
                kind: LOW_USAGE.to_owned(),
                node: skill_node(&l.skill),
                origin: graph
                    .skills
                    .get(&l.skill)
                    .map_or(Origin::User, |n| n.origin),
                impact: r.eligible_sessions,
                detail: format!(
                    "teammate '{}' loaded skill '{}' in {} of {} sessions",
                    l.teammate, l.skill, r.load_count, r.eligible_sessions
                ),
                teammate: Some(l.teammate.clone()),
                skill: Some(l.skill.clone()),
            })
        })
        .collect()
}
