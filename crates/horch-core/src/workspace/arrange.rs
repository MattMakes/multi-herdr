use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};

use crate::execution::TilingMode;
use crate::fsx::{DirLock, DirLockGuard, FsxError};
use crate::messaging::mailbox::Mailbox;
use crate::runtime::process::spawn_unattended;
use crate::runtime::RuntimeContext;
use crate::workspace::app_tree::{self, AppTab};
use crate::workspace::balance;
use crate::workspace::hc::{AppDocument, HcApp, Saved};
use crate::workspace::host::PaneHost;
use crate::workspace::layout::{self, Orchestrator};
use crate::workspace::model::{Layout, LayoutPane, Pane};
use crate::workspace::place::{self, Placement, Split, WorkerTab};
use crate::workspace::tile::{self, Fleet, FocusState, Op, Plan, TabShape, Worker};

pub const TELEMETRY_WORKSPACE_LABEL: &str = "horch telemetry";

const MAX_BALANCE_OPS: usize = 24;

const LOCK_WAIT: Duration = Duration::from_secs(20);
const LOCK_STALE: Duration = Duration::from_secs(60 * 60);

const APP_SHOWS_A_CHANGE: Duration = Duration::from_secs(2);
const APP_POLL: Duration = Duration::from_millis(50);
const APP_TAKES_THE_DOCUMENT: Duration = Duration::from_secs(1);
const MAX_CONFLICTS: usize = 10;

fn is_telemetry_space(herdr: &PaneHost, workspace_id: &str) -> bool {
    herdr.workspace_list().is_ok_and(|list| {
        list.iter().any(|w| {
            w.workspace_id == workspace_id && w.label.as_deref() == Some(TELEMETRY_WORKSPACE_LABEL)
        })
    })
}

struct TabState {
    tab_id: String,
    label: String,
    layout: Layout,
}

impl TabState {
    fn holds(&self, pane_id: &str) -> bool {
        self.layout.panes.iter().any(|p| p.pane_id == pane_id)
    }
}

struct Snapshot {
    tabs: Vec<TabState>,
    orchestrator: String,
    orchestrator_tab: String,
    active_tab: Option<String>,
    roles: HashMap<String, String>,
}

impl Snapshot {
    fn shapes(&self) -> Vec<TabShape> {
        self.tabs
            .iter()
            .map(|t| TabShape::from_layout(&t.layout))
            .collect()
    }

    fn workers_in<'t>(
        &'t self,
        tab: &'t TabState,
        newcomer: Option<&'t str>,
    ) -> impl Iterator<Item = &'t LayoutPane> {
        let all = tab.tab_id == self.orchestrator_tab || tile::is_worker_tab_label(&tab.label);
        tab.layout.panes.iter().filter(move |p| {
            p.pane_id != self.orchestrator
                && (all
                    || self.roles.contains_key(&p.pane_id)
                    || newcomer == Some(p.pane_id.as_str()))
        })
    }

    fn fleet(&self, newcomer: Option<&str>) -> Fleet {
        let workers = self.tabs.iter().flat_map(|t| {
            self.workers_in(t, newcomer).map(|p| Worker {
                pane: p.pane_id.clone(),
                tab_id: t.tab_id.clone(),
                x: p.rect.x,
                y: p.rect.y,
            })
        });
        Fleet {
            tabs: self.tabs.iter().map(|t| t.tab_id.clone()).collect(),
            workers: workers.collect(),
            newcomer: newcomer.map(str::to_owned),
        }
    }

    fn is_laid_out(&self, fleet: &Fleet) -> bool {
        let holds_workers = |t: &&TabState| fleet.workers.iter().any(|w| w.tab_id == t.tab_id);
        let tabs: Vec<&TabState> = self.tabs.iter().filter(holds_workers).collect();
        let shapes: Vec<TabShape> = tabs
            .iter()
            .map(|t| TabShape::from_layout(&t.layout))
            .collect();
        (1..)
            .zip(&tabs)
            .all(|(n, t)| t.label == tile::worker_tab_label(n) && t.tab_id != self.orchestrator_tab)
            && tile::is_canonical(&shapes, fleet.workers.len())
    }

    fn focus_state(&self) -> Option<FocusState> {
        let tab = self.active_tab.clone()?;
        let pane = self
            .tabs
            .iter()
            .find(|t| t.tab_id == tab)?
            .layout
            .focused_pane_id
            .clone()?;
        Some(FocusState { tab, pane })
    }

    fn zoomed_tab(&self, fleet: &Fleet) -> Option<&str> {
        self.tabs
            .iter()
            .filter(|t| fleet.workers.iter().any(|w| w.tab_id == t.tab_id))
            .find(|t| t.layout.zoomed)
            .map(|t| t.tab_id.as_str())
    }
}

fn gather(ctx: &RuntimeContext, herdr: &PaneHost, workspace_id: &str) -> Result<Snapshot> {
    let tabs = read_tabs(herdr, workspace_id)?;
    if tabs.is_empty() {
        bail!("workspace {workspace_id} has no panes");
    }
    let roles = roles(ctx, workspace_id);
    let orchestrator = find_orchestrator(&roles, &tabs).context(
        "no orchestrator in this workspace: no pane is registered for the role and no \
         full-height pane sits on the first tab. Register one with `horch register \
         orchestrator` in its pane, then tile again",
    )?;
    let orchestrator_tab = tabs
        .iter()
        .find(|t| t.holds(&orchestrator))
        .map(|t| t.tab_id.clone())
        .expect("the orchestrator was found in one of these tabs");

    let active_tab = active_tab(herdr, workspace_id).or_else(|| Some(orchestrator_tab.clone()));

    Ok(Snapshot {
        tabs,
        orchestrator,
        orchestrator_tab,
        active_tab,
        roles,
    })
}

fn read_tabs(herdr: &PaneHost, workspace_id: &str) -> Result<Vec<TabState>> {
    let tabs = herdr.tab_list(workspace_id)?;
    let panes = herdr.pane_list(workspace_id)?;
    tabs.into_iter()
        .filter_map(|tab| {
            let probe = panes
                .iter()
                .find(|p| p.tab_id.as_deref() == Some(tab.tab_id.as_str()))?;
            Some(
                herdr
                    .pane_layout(Some(&probe.pane_id))
                    .map(|layout| TabState {
                        tab_id: tab.tab_id,
                        label: tab.label.unwrap_or_default(),
                        layout,
                    }),
            )
        })
        .collect()
}

fn active_tab(herdr: &PaneHost, workspace_id: &str) -> Option<String> {
    herdr
        .workspace_list()
        .ok()?
        .into_iter()
        .find(|w| w.workspace_id == workspace_id)?
        .active_tab_id
}

fn find_orchestrator(roles: &HashMap<String, String>, tabs: &[TabState]) -> Option<String> {
    registered_orchestrator(roles)
        .filter(|id| tabs.iter().any(|t| t.holds(id)))
        .or_else(|| {
            let first = tabs.iter().find(|t| !tile::is_worker_tab_label(&t.label))?;
            layout::pick_orchestrator(&first.layout, Orchestrator::Infer)
        })
}

fn registered_orchestrator(roles: &HashMap<String, String>) -> Option<String> {
    roles
        .iter()
        .find(|(_, role)| role.as_str() == "orchestrator")
        .map(|(pane_id, _)| pane_id.clone())
}

pub fn open_worker_pane(
    ctx: &RuntimeContext,
    host: &PaneHost,
    workspace_id: &str,
    cwd: &Path,
) -> Result<String> {
    if let Some(app) = host.app() {
        return open_worker_pane_in_app(ctx, host, app, workspace_id, cwd);
    }
    let tabs = worker_tabs(ctx, host, workspace_id, place::split_columns_first)?;
    open_at(host, workspace_id, cwd, place::place(&tabs))
}

fn open_at(host: &PaneHost, workspace_id: &str, cwd: &Path, at: Placement) -> Result<String> {
    match at {
        Placement::Split(Split { from, direction }) => host.pane_split(&from, direction),
        Placement::NewTab { label } => host.tab_new(workspace_id, &label, &cwd.to_string_lossy()),
    }
}

fn open_worker_pane_in_app(
    ctx: &RuntimeContext,
    host: &PaneHost,
    app: &HcApp,
    workspace_id: &str,
    cwd: &Path,
) -> Result<String> {
    let fleet = AppFleet::of(ctx, app, workspace_id);
    let turn = app_turn(ctx);
    let before = turn.as_ref().map_err(|e| anyhow!("{e:#}"));
    let before = before.and_then(|_| fleet.even_out(None));
    let tabs = match &before {
        Ok(repair) => repair.tabs.iter().map(room_in).collect(),
        Err(_) => worker_tabs(ctx, host, workspace_id, place::split_rows_first)?,
    };
    let pane = open_at(host, workspace_id, cwd, place::place(&tabs))?;
    let after = app
        .mark_worker(&pane)
        .and(before)
        .and_then(|_| fleet.even_out(Some(&pane)));
    let problem = match after {
        Ok(repair) => repair.left_alone.join("; "),
        Err(e) => format!("{e:#}"),
    };
    if !problem.is_empty() {
        eprintln!("horch: could not even out every worker tab ({problem}); carrying on");
    }
    Ok(pane)
}

fn arrange_app(
    ctx: &RuntimeContext,
    host: &PaneHost,
    app: &HcApp,
    workspace_id: &str,
    plan_only: bool,
) -> Result<String> {
    let fleet = AppFleet::of(ctx, app, workspace_id);
    let outcome = if plan_only {
        fleet.uneven_tabs(None).map(|(_, repair)| repair)
    } else {
        app_turn(ctx).and_then(|_turn| fleet.even_out(None))
    };
    let repair = match outcome {
        Ok(repair) => repair,
        Err(e) => return Ok(format!("no worker tab changed: {e:#}\n")),
    };
    let workers: usize = repair.tabs.iter().map(|t| t.terminals.len()).sum();
    let mut out = format!(
        "{workers} worker(s) over {} worker tab(s): {} {}\n",
        repair.tabs.len(),
        if plan_only {
            "would even out"
        } else {
            "evened out"
        },
        match repair.uneven.as_slice() {
            [] => "nothing".to_string(),
            uneven => labels(uneven),
        }
    );
    for note in &repair.left_alone {
        out.push_str(&format!("left alone: {note}\n"));
    }
    if repair.tabs.len() > tile::tab_count(workers) {
        out.push_str("horch does not move a worker to another tab in the Herdr app\n");
    }
    if !plan_only {
        out.push('\n');
        out.push_str(&report(ctx, host, workspace_id)?);
    }
    Ok(out)
}

fn app_turn(ctx: &RuntimeContext) -> Result<DirLockGuard> {
    DirLock::acquire(
        &ctx.paths.default_state_root,
        "app-layout",
        LOCK_STALE,
        LOCK_WAIT,
    )
    .context("waiting for another horch that arranges the Herdr app")
}

fn room_in(tab: &AppTab) -> WorkerTab {
    let next = match &tab.grid {
        Some(grid) => grid.next_split(),
        None => {
            let mut workers = tab.terminals.clone();
            workers.sort_by_key(|address| place::creation_order(address));
            place::split_rows_first(&workers)
        }
    };
    WorkerTab {
        label: tab.label.clone(),
        next,
    }
}

struct Repair {
    tabs: Vec<AppTab>,
    uneven: Vec<AppTab>,
    left_alone: Vec<String>,
}

fn labels(tabs: &[AppTab]) -> String {
    let labels: Vec<&str> = tabs.iter().map(|t| t.label.as_str()).collect();
    labels.join(", ")
}

struct AppFleet<'a> {
    app: &'a HcApp,
    workspace_id: &'a str,
    roles: HashMap<String, String>,
}

impl<'a> AppFleet<'a> {
    fn of(ctx: &RuntimeContext, app: &'a HcApp, workspace_id: &'a str) -> Self {
        Self {
            app,
            workspace_id,
            roles: roles(ctx, workspace_id),
        }
    }

    fn even_out(&self, newcomer: Option<&str>) -> Result<Repair> {
        let mut conflicts = 0;
        loop {
            let (mut document, mut repair) = self.uneven_tabs(newcomer)?;
            if repair.uneven.is_empty() {
                return Ok(repair);
            }
            for tab in &repair.uneven {
                app_tree::even_out(&mut document.value, &tab.id);
            }
            match self.app.set_layout_document(&document)? {
                Saved::Written => {
                    std::thread::sleep(APP_TAKES_THE_DOCUMENT);
                    repair.tabs = self.worker_tabs(&document)?;
                    return Ok(repair);
                }
                Saved::Conflict => conflicts += 1,
            }
            if conflicts == MAX_CONFLICTS {
                let uneven = std::mem::take(&mut repair.uneven);
                repair.left_alone.push(format!(
                    "{} stays uneven, because the layout changed {MAX_CONFLICTS} times \
                     during the repair",
                    labels(&uneven)
                ));
                return Ok(repair);
            }
        }
    }

    fn uneven_tabs(&self, newcomer: Option<&str>) -> Result<(AppDocument, Repair)> {
        let (document, tabs) = self.settled_tabs(newcomer)?;
        let marked = self.app.marked_workers(self.workspace_id)?;
        let is_worker = |pane: &String| marked.contains(pane) || self.roles.contains_key(pane);
        let mut repair = Repair {
            tabs: Vec::new(),
            uneven: Vec::new(),
            left_alone: Vec::new(),
        };
        for tab in &tabs {
            let label = &tab.label;
            match &tab.grid {
                Some(grid) if grid.is_even() => {}
                None => repair
                    .left_alone
                    .push(format!("{label} has a layout that horch does not know")),
                Some(_) if !tab.terminals.iter().all(is_worker) => repair
                    .left_alone
                    .push(format!("{label} holds a pane that horch did not open")),
                Some(grid) if grid.panes() > tile::CAPACITY => repair
                    .left_alone
                    .push(format!("{label} holds more than {} panes", tile::CAPACITY)),
                Some(_) => repair.uneven.push(tab.clone()),
            }
        }
        repair.tabs = tabs;
        Ok((document, repair))
    }

    fn settled_tabs(&self, newcomer: Option<&str>) -> Result<(AppDocument, Vec<AppTab>)> {
        if !self.app.window_open() {
            bail!("the window of the Herdr app is closed");
        }
        let until = Instant::now() + APP_SHOWS_A_CHANGE;
        loop {
            let document = self.app.layout_document()?;
            let tabs = self.worker_tabs(&document)?;
            let live = self.app.live_terminals(self.workspace_id)?;
            let shown = |pane: &str| tabs.iter().any(|t| t.terminals.iter().any(|p| p == pane));
            if newcomer.is_none_or(shown)
                && tabs
                    .iter()
                    .flat_map(|t| &t.terminals)
                    .all(|p| live.contains(p))
            {
                return Ok((document, tabs));
            }
            if Instant::now() >= until {
                bail!(
                    "the Herdr app did not show the change within {} s",
                    APP_SHOWS_A_CHANGE.as_secs()
                );
            }
            std::thread::sleep(APP_POLL);
        }
    }

    fn worker_tabs(&self, document: &AppDocument) -> Result<Vec<AppTab>> {
        let tabs = app_tree::tabs(&document.value, self.workspace_id).with_context(|| {
            format!(
                "the layout document of the Herdr app does not describe the tabs of {}",
                self.workspace_id
            )
        })?;
        let orchestrator = registered_orchestrator(&self.roles);
        let is_worker_tab = |tab: &AppTab| {
            tile::is_worker_tab_label(&tab.label)
                && orchestrator
                    .as_ref()
                    .is_none_or(|o| !tab.terminals.contains(o))
        };
        Ok(tabs.into_iter().filter(is_worker_tab).collect())
    }
}

fn worker_tabs(
    ctx: &RuntimeContext,
    host: &PaneHost,
    workspace_id: &str,
    next_split: fn(&[String]) -> Option<Split>,
) -> Result<Vec<WorkerTab>> {
    let mut panes = host.pane_list(workspace_id)?;
    panes.sort_by_key(|p| place::creation_order(&p.pane_id));
    let orchestrator = registered_orchestrator(&roles(ctx, workspace_id));
    let in_tab = |p: &&Pane, tab_id: &str| p.tab_id.as_deref() == Some(tab_id);
    let tabs = host.tab_list(workspace_id)?.into_iter();
    Ok(tabs
        .filter_map(|tab| {
            let label = tab.label.filter(|l| tile::is_worker_tab_label(l))?;
            let workers: Vec<String> = panes
                .iter()
                .filter(|p| in_tab(p, &tab.tab_id))
                .map(|p| p.pane_id.clone())
                .collect();
            let is_worker_tab = orchestrator.as_ref().is_none_or(|o| !workers.contains(o));
            is_worker_tab.then(|| WorkerTab {
                label,
                next: next_split(&workers),
            })
        })
        .collect())
}

fn apply(herdr: &PaneHost, plan: &Plan) -> Result<usize> {
    let mut created: HashMap<usize, String> = HashMap::new();
    for op in &plan.ops {
        apply_op(herdr, op, &mut created)?;
    }
    Ok(plan.ops.len())
}

fn apply_op(herdr: &PaneHost, op: &Op, created: &mut HashMap<usize, String>) -> Result<()> {
    match op {
        Op::NewTab { pane, tab_index } => {
            let result = herdr.pane_move_new_tab(pane, &tile::worker_tab_label(*tab_index))?;
            declined(op, result.changed, result.reason.as_deref())?;
            let tab_id = result
                .created_tab
                .map(|t| t.tab_id)
                .or(result.pane.tab_id)
                .with_context(|| format!("herdr moved {pane} to a new tab but did not name it"))?;
            created.insert(*tab_index, tab_id);
            Ok(())
        }
        Op::Move {
            pane,
            tab_index,
            split,
            target,
            ratio,
        } => {
            let tab_id = created
                .get(tab_index)
                .with_context(|| format!("tab {tab_index} was never created"))?;
            let result = herdr.pane_move(pane, tab_id, *split, Some(target), Some(*ratio))?;
            declined(op, result.changed, result.reason.as_deref())
        }
    }
}

fn declined(op: &Op, changed: bool, reason: Option<&str>) -> Result<()> {
    if changed {
        return Ok(());
    }
    let why = match reason {
        Some("zoomed_tab") => "a tab is zoomed; unzoom it and tile again".to_string(),
        Some(r) => format!("herdr declined it ({r})"),
        None => "herdr declined it".to_string(),
    };
    bail!(
        "stopped part way: {why}.\n  the move that failed: {}\n  no pane was closed, so nothing \
         is lost; run `horch tile` again to finish",
        tile::command_line(op)
    );
}

fn balance_tab(herdr: &PaneHost, mut layout: Layout) -> Result<usize> {
    let mut applied = 0;
    let mut last: Option<(String, i64)> = None;
    for _ in 0..MAX_BALANCE_OPS {
        let shape = TabShape::from_layout(&layout);
        let Some(op) = tile::balance_op(&shape) else {
            break;
        };
        if last.as_ref() == Some(&(op.pane.clone(), op.from_x)) {
            break;
        }
        last = Some((op.pane.clone(), op.from_x));
        let out = herdr.pane_resize(&op.pane, op.direction.as_str(), op.amount)?;
        applied += 1;
        if !out.changed {
            break;
        }
        layout = out.layout;
    }
    Ok(applied)
}

fn balance_all(herdr: &PaneHost, snapshot: &Snapshot) -> Result<usize> {
    snapshot
        .tabs
        .iter()
        .filter(|t| tile::is_worker_tab_label(&t.label) && !t.holds(&snapshot.orchestrator))
        .map(|t| balance_tab(herdr, t.layout.clone()))
        .sum()
}

fn restore_focus(
    herdr: &PaneHost,
    after: &Snapshot,
    before: Option<&FocusState>,
    before_tab: Option<&str>,
) -> Option<String> {
    let Some(before) = before else {
        let tab = before_tab?;
        let _ = herdr.tab_focus(if after.tabs.iter().any(|t| t.tab_id == tab) {
            tab
        } else {
            &after.orchestrator_tab
        });
        return None;
    };
    if after.focus_state().as_ref() == Some(before) {
        return Some(format!("focus: kept {} {}\n", before.tab, before.pane));
    }
    let target = tile::focus_target(before, &after.shapes(), &after.orchestrator)?;
    let _ = herdr.tab_focus(&target.tab);
    let (pane, landed) = match target.pane.as_deref() {
        Some(pane) => (
            pane.to_string(),
            herdr.pane_focus_walk(&target.tab, pane).unwrap_or(false),
        ),
        None => ("herdr's own choice".to_string(), true),
    };
    Some(if !landed {
        format!(
            "focus: {} {} is out of reach; herdr keeps its own choice\n",
            target.tab, pane
        )
    } else if target.kept {
        format!("focus: kept {} {}\n", target.tab, pane)
    } else {
        format!(
            "focus: moved to {} {} ({})\n",
            target.tab, pane, target.reason
        )
    })
}

fn tile_lock(dir: &Path, stale_after: Duration, wait: Duration) -> Result<Option<DirLockGuard>> {
    match DirLock::acquire(dir, "tile", stale_after, wait) {
        Ok(guard) => Ok(Some(guard)),
        Err(FsxError::LockTimeout { .. }) => Ok(None),
        Err(e) => Err(e).context("taking the tile lock"),
    }
}

fn roles(ctx: &RuntimeContext, workspace_id: &str) -> HashMap<String, String> {
    Mailbox::in_context(ctx, workspace_id)
        .panes_to_roles()
        .into_iter()
        .collect()
}

pub fn run(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    workspace_id: &str,
    newcomer: Option<&str>,
    plan_only: bool,
) -> Result<String> {
    if is_telemetry_space(herdr, workspace_id) {
        bail!("workspace {workspace_id} is the telemetry space; horch tile leaves it alone");
    }
    if let Some(app) = herdr.app() {
        return arrange_app(ctx, herdr, app, workspace_id, plan_only);
    }
    if plan_only {
        let snapshot = gather(ctx, herdr, workspace_id)?;
        Ok(plan_report(&snapshot, &snapshot.fleet(newcomer)))
    } else {
        run_live(ctx, herdr, workspace_id, newcomer)
    }
}

fn plan_report(snapshot: &Snapshot, fleet: &Fleet) -> String {
    let plan = tile::plan(fleet);
    let workers = plan.placement.len();
    let mut out = format!(
        "{} worker(s) over {} worker tab(s); {} move(s) to get there\n\n",
        workers,
        tile::tab_count(workers),
        plan.ops.len()
    );
    if snapshot.is_laid_out(fleet) {
        out.push_str(
            "the grid is already laid out; `horch tile` would only even out the \
                      columns and change nothing else\n\n",
        );
    } else {
        out.push_str("move every worker into a new worker tab, slot by slot:\n");
        for op in &plan.ops {
            out.push_str(&format!("  {}\n", tile::command_line(op)));
        }
        out.push_str(
            "\nemptied tabs close themselves, so no tab is ever closed by hand.\n\
             then: even out every column, and put focus back where it was.\n\n",
        );
    }
    out.push_str(&tile::render_target(
        &plan,
        &snapshot.orchestrator,
        &snapshot.roles,
    ));
    out
}

fn wait_for_turn(ctx: &RuntimeContext, workspace_id: &str) -> Result<DirLockGuard> {
    let dir = Mailbox::in_context(ctx, workspace_id).dir().to_path_buf();
    tile_lock(&dir, LOCK_STALE, LOCK_WAIT)?.with_context(|| {
        format!(
            "another tile is still running in workspace {workspace_id} (waited {}s). Try again",
            LOCK_WAIT.as_secs()
        )
    })
}

fn run_live(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    workspace_id: &str,
    newcomer: Option<&str>,
) -> Result<String> {
    let _lock = wait_for_turn(ctx, workspace_id)?;
    let snapshot = gather(ctx, herdr, workspace_id)?;
    let fleet = &snapshot.fleet(newcomer);
    if let Some(tab) = snapshot.zoomed_tab(fleet) {
        bail!(
            "tab {tab} is zoomed, and herdr refuses to move panes into or out of a zoomed tab. \
             Unzoom it, then tile again"
        );
    }
    let workers = fleet.workers.len();
    let already = snapshot.is_laid_out(fleet);
    let was = snapshot.focus_state();
    let was_tab = snapshot.active_tab.clone();
    let (moved, snapshot) = if already {
        (0, snapshot)
    } else {
        let moved = apply(herdr, &tile::plan(fleet))?;
        (moved, gather(ctx, herdr, workspace_id)?)
    };

    let resized = balance_all(herdr, &snapshot)?;
    let focus = (!already)
        .then(|| restore_focus(herdr, &snapshot, was.as_ref(), was_tab.as_deref()))
        .flatten();
    let mut out = format!(
        "{} worker(s) over {} worker tab(s): {} pane move(s), {} resize(s)\n",
        workers,
        tile::tab_count(workers),
        moved,
        resized
    );
    out.extend(focus);
    if already {
        out.push_str("the grid was already laid out; only the columns needed evening\n");
    }
    out.push('\n');
    out.push_str(&report(ctx, herdr, workspace_id)?);
    Ok(out)
}

pub fn workspace_of(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    pane: Option<&str>,
    workspace: Option<&str>,
) -> Result<String> {
    match (workspace.filter(|s| !s.is_empty()), pane) {
        (Some(ws), _) => Ok(ws.to_string()),
        (None, Some(pane)) => herdr
            .pane_get(pane)?
            .workspace_id
            .with_context(|| format!("herdr did not say which workspace holds {pane}")),
        (None, None) => Ok(Mailbox::resolve_in(herdr, ctx)
            .context(
                "horch needs --workspace, or to run inside a herdr pane or a Herdr app terminal \
                 (HERDR_PANE_ID and HC_TERMINAL_ID are unset) or with HORCH_WORKSPACE_ID set",
            )?
            .workspace_id()
            .to_string()),
    }
}

pub fn after_change(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    workspace_id: &str,
    newcomer: Option<&str>,
) {
    if !herdr.caps().geometry {
        return;
    }
    if ctx.settings.tiling == TilingMode::Disabled {
        if let Ok(layout) = herdr.pane_layout(newcomer) {
            equalize_quietly(herdr, layout);
        }
        return;
    }
    match run(ctx, herdr, workspace_id, newcomer, false) {
        Ok(_) => {}
        Err(e) => eprintln!("horch: could not lay the grid out ({e:#}); carrying on"),
    }
}

pub fn close_worker_pane(ctx: &RuntimeContext, host: &PaneHost, pane: &str) -> Result<()> {
    let space = host.app().and_then(|app| app.pane_get(pane).ok());
    host.pane_close(pane)?;
    if let Some(workspace_id) = space.and_then(|p| p.workspace_id) {
        settle_after_close(ctx, &workspace_id);
    }
    Ok(())
}

pub fn settle_after_close(ctx: &RuntimeContext, workspace_id: &str) {
    let Some(exe) = ctx.bins.current_exe.clone() else {
        return;
    };
    let mut cmd = std::process::Command::new(exe);
    let subcommand = if ctx.settings.tiling == TilingMode::Automatic {
        "tile"
    } else {
        "balance"
    };
    cmd.args([
        subcommand,
        "--workspace",
        workspace_id,
        "--settle-ms",
        "600",
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    let _ = spawn_unattended(&mut cmd);
}

pub fn report(ctx: &RuntimeContext, herdr: &PaneHost, workspace_id: &str) -> Result<String> {
    if let Some(app) = herdr.app() {
        return report_app(ctx, herdr, app, workspace_id);
    }
    let tabs = read_tabs(herdr, workspace_id)?;
    let roles = roles(ctx, workspace_id);
    let orchestrator = find_orchestrator(&roles, &tabs);
    let on_worker_tabs = tabs
        .iter()
        .filter(|t| tile::is_worker_tab_label(&t.label))
        .map(|t| t.layout.panes.len())
        .sum();
    let mut worker_tab = 0;
    let mut analyses = Vec::new();
    let mut notes = Vec::new();
    for tab in &tabs {
        let on_this_tab = orchestrator.as_deref().filter(|id| tab.holds(id));
        let who = on_this_tab.map_or(Orchestrator::Absent, Orchestrator::Pane);
        notes.push(if on_this_tab.is_some() {
            orchestrator_verdict(tab.layout.panes.len() - 1)
        } else if tile::is_worker_tab_label(&tab.label) {
            worker_tab += 1;
            verdict(
                &tab.layout,
                tile::workers_on_tab(worker_tab, on_worker_tabs),
            )
        } else {
            "not a worker tab".to_string()
        });
        analyses.push(layout::analyze_with(&tab.layout, who));
    }
    Ok(layout::render_all(&analyses, &notes, &roles))
}

fn app_sizes(app: &HcApp, workspace_id: &str) -> Result<HashMap<String, String>> {
    let document = app.layout_document()?;
    let tabs = app_tree::tabs(&document.value, workspace_id)
        .context("the layout document does not describe this space")?;
    let shown = app.shown_tab();
    let mut sizes = HashMap::new();
    for tab in &tabs {
        for terminal in &tab.terminals {
            let place = tab.grid.as_ref().and_then(|g| g.place_of(terminal));
            let mut size = place.unwrap_or_else(|| "not in a grid".to_string());
            if shown.as_ref() == Some(&tab.id) {
                if let Some((cols, rows)) = app.cells(terminal) {
                    size.push_str(&format!(", {cols}x{rows} cells"));
                }
            }
            sizes.insert(terminal.clone(), size);
        }
    }
    Ok(sizes)
}

fn report_app(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    app: &HcApp,
    workspace_id: &str,
) -> Result<String> {
    let tabs = herdr.tab_list(workspace_id)?;
    let mut panes = herdr.pane_list(workspace_id)?;
    panes.sort_by_key(|p| place::creation_order(&p.pane_id));
    let roles = roles(ctx, workspace_id);
    let (sizes, limit) = match app_sizes(app, workspace_id) {
        Ok(sizes) => (
            sizes,
            "the Herdr app gives cells only for the shown tab".to_string(),
        ),
        Err(e) => (HashMap::new(), format!("the sizes are not known: {e:#}")),
    };

    let mut out = format!("space {workspace_id}\n");
    for tab in &tabs {
        let label_suffix = tab
            .label
            .as_deref()
            .filter(|l| !l.is_empty())
            .map(|l| format!(" ({l})"))
            .unwrap_or_default();
        out.push_str(&format!(
            "  tab {} {}{label_suffix}\n",
            tab.number, tab.tab_id
        ));
        let in_tab = |p: &&Pane| p.tab_id.as_deref() == Some(tab.tab_id.as_str());
        push_terminals(&mut out, panes.iter().filter(in_tab), &roles, &sizes);
    }
    let untabbed: Vec<&Pane> = panes.iter().filter(|p| p.tab_id.is_none()).collect();
    if !untabbed.is_empty() {
        out.push_str("  in a tab that the Herdr app chose\n");
        push_terminals(&mut out, untabbed.into_iter(), &roles, &sizes);
    }
    out.push_str(&format!("{limit}\n"));
    Ok(out)
}

fn push_terminals<'p>(
    out: &mut String,
    panes: impl Iterator<Item = &'p Pane>,
    roles: &HashMap<String, String>,
    sizes: &HashMap<String, String>,
) {
    for pane in panes {
        let role = roles
            .get(&pane.pane_id)
            .map(|r| format!(" [{r}]"))
            .unwrap_or_default();
        let agent = pane.agent.as_deref().unwrap_or("shell");
        let status = pane.agent_status.as_deref().unwrap_or("none");
        let size = sizes
            .get(&pane.pane_id)
            .map(|s| format!(", {s}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "    {}{role}: {agent} ({status}){size}\n",
            pane.pane_id
        ));
    }
}

fn orchestrator_verdict(workers: usize) -> String {
    match workers {
        0 => "the orchestrator alone in its tab".to_string(),
        n => format!(
            "NOT the fleet grid; run `horch tile` ({n} worker pane(s) beside the orchestrator)"
        ),
    }
}

fn verdict(layout: &Layout, expected: usize) -> String {
    let shape = TabShape::from_layout(layout);
    let panes = shape.panes.len();
    if tile::tab_is_canonical(&shape, expected) {
        format!(
            "matches the fleet grid, {panes}/{} slots filled",
            tile::CAPACITY
        )
    } else {
        format!("NOT the fleet grid; run `horch tile` ({panes} worker pane(s))")
    }
}

const MAX_OPS: usize = 24;

pub fn equalize(herdr: &PaneHost, mut layout: Layout) -> Result<usize> {
    if !herdr.caps().geometry {
        return Ok(0);
    }
    let mut applied = 0;
    let mut last: Option<(String, i64)> = None;

    for _ in 0..MAX_OPS {
        let Some(op) = balance::plan(&layout).into_iter().next() else {
            break;
        };
        if last.as_ref() == Some(&(op.pane.clone(), op.from_x)) {
            break;
        }
        last = Some((op.pane.clone(), op.from_x));

        let out = herdr.pane_resize(&op.pane, op.direction.as_str(), op.amount)?;
        applied += 1;
        if !out.changed {
            break;
        }
        layout = out.layout;
    }
    Ok(applied)
}

pub fn equalize_quietly(herdr: &PaneHost, layout: Layout) {
    if let Err(e) = equalize(herdr, layout) {
        eprintln!("horch: could not even out the worker columns ({e:#}); carrying on");
    }
}

pub fn balance_targets(
    ctx: &RuntimeContext,
    herdr: &PaneHost,
    pane: Option<&str>,
    workspace: Option<&str>,
) -> Result<Vec<Layout>> {
    if let Some(pane) = pane {
        return Ok(vec![herdr.pane_layout(Some(pane))?]);
    }
    let workspace = workspace_of(ctx, herdr, None, workspace)?;
    let tabs = read_tabs(herdr, &workspace)?;
    Ok(tabs
        .into_iter()
        .filter(|t| tile::is_worker_tab_label(&t.label))
        .map(|t| t.layout)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declined_move_names_the_command_and_says_nothing_was_lost() {
        let op = Op::Move {
            pane: "w0:p2".into(),
            tab_index: 1,
            split: crate::workspace::model::Direction::Right,
            target: "w0:p1".into(),
            ratio: 0.5,
        };
        let err = declined(&op, false, Some("zoomed_tab"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("unzoom"), "{err}");
        assert!(err.contains("herdr pane move w0:p2"), "{err}");
        assert!(err.contains("no pane was closed"), "{err}");
        assert!(declined(&op, true, None).is_ok());
    }

    const SHORT_WAIT: Duration = Duration::from_millis(300);

    #[test]
    fn the_tile_lock_is_created_and_released_on_drop() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tile.lock");
        let first = tile_lock(tmp.path(), LOCK_STALE, SHORT_WAIT)
            .unwrap()
            .expect("a free lock");
        assert!(path.exists());
        drop(first);
        assert!(!path.exists(), "the lock is released on drop");
    }

    #[test]
    fn a_lock_that_cannot_be_created_is_an_error_not_a_wait() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a-file");
        std::fs::write(&file, "").unwrap();
        let err = tile_lock(&file.join("mailbox"), LOCK_STALE, SHORT_WAIT)
            .expect_err("no directory, no lock");
        assert!(
            format!("{err:#}").starts_with("taking the tile lock: "),
            "{err:#}"
        );
    }

    #[test]
    fn a_live_holders_lock_is_waited_on() {
        let tmp = tempfile::tempdir().unwrap();
        let _held = tile_lock(tmp.path(), LOCK_STALE, SHORT_WAIT)
            .unwrap()
            .expect("a free lock");
        let second = tile_lock(tmp.path(), LOCK_STALE, SHORT_WAIT).unwrap();
        assert!(second.is_none(), "a live holder keeps the lock");
    }

    #[test]
    fn a_fresh_lock_whose_holder_died_is_taken_over_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tile.lock");
        let held = tile_lock(tmp.path(), LOCK_STALE, SHORT_WAIT)
            .unwrap()
            .expect("a free lock");
        let owner = path.join("owner");
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&owner).unwrap()).unwrap();
        json["pid"] = serde_json::json!(2_000_000_000u32);
        json["started"] = serde_json::Value::Null;
        std::fs::write(&owner, serde_json::to_vec(&json).unwrap()).unwrap();
        std::mem::forget(held);
        let taken = tile_lock(tmp.path(), LOCK_STALE, SHORT_WAIT).unwrap();
        assert!(taken.is_some(), "a dead holder's lock is broken at once");
    }

    #[test]
    fn a_stale_lock_is_taken_over_rather_than_waited_on() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tile.lock");
        std::fs::write(&path, "").unwrap();
        let taken = tile_lock(tmp.path(), Duration::ZERO, SHORT_WAIT).unwrap();
        assert!(
            taken.is_some(),
            "a lock older than the stale age is taken over"
        );
        assert!(path.is_dir(), "and the new holder now owns it");
        drop(taken);
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn hcb_16_without_the_layout_document_tile_and_layout_say_why_and_change_nothing() {
        use crate::runtime::MapEnv;
        use crate::workspace::model::{LayoutPane, Rect};

        let dir = tempfile::tempdir().unwrap();
        let hc_bin = dir.path().join("hc");
        let app_bin = dir.path().join("herdr-app");
        let sock = dir.path().join("default.sock");
        std::fs::write(&sock, b"").unwrap();
        let hc_body = r#"#!/bin/sh
if [ "$1" = warm ]; then exit 0; fi
d=$(dirname "$0")
printf 'hc %s\n' "$*" >> "$d/calls"
case "$1" in
ls) printf '{"hidden_finished":0,"terminals":[{"address":"t1"},{"address":"t2"}]}\n';;
get)
  case "$3" in
  t1) printf '{"address":"t1","state":"live","labels":{"herdr.space":"sp1","herdr.tab":"tb1"},"status":{"app":"claude-code","state":"idle"},"status_ms":10}\n';;
  t2) printf '{"address":"t2","state":"live","labels":{"herdr.space":"sp1","herdr.tab":"tb1"},"status":{"app":"codex","state":"working"},"status_ms":20}\n';;
  esac;;
esac"#;
        let app_body = r#"#!/bin/sh
if [ "$1" = warm ]; then exit 0; fi
d=$(dirname "$0")
printf 'app %s\n' "$*" >> "$d/calls"
case "$1" in
status) exit 0;;
ls) printf '{"spaces":[{"id":"sp1","name":"fleet","folder":"/w","active":true,"tabs":[{"id":"tb1","name":"1","active":true,"settled":false,"terminals":[{"terminal":"t1","pane":"p1"},{"terminal":"t2","pane":"p2"}]}]}]}\n';;
*) exit 1;;
esac"#;
        assert!(
            crate::test_support::write_warmed(&hc_bin, hc_body, &["warm"])
                .status
                .success()
        );
        assert!(
            crate::test_support::write_warmed(&app_bin, app_body, &["warm"])
                .status
                .success()
        );

        let state = dir.path().join("state");
        let env = MapEnv::new(dir.path())
            .with("HOME", &dir.path().to_string_lossy())
            .with("HORCH_STATE_DIR", &state.to_string_lossy())
            .with("HC_TERMINAL_ID", "t1")
            .with("HORCH_HC_BIN", &hc_bin.to_string_lossy())
            .with("HORCH_HERDR_APP_BIN", &app_bin.to_string_lossy())
            .with("HC_TERMINAL_SOCKET", &sock.to_string_lossy());
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let host = PaneHost::of(&ctx);

        after_change(&ctx, &host, "sp1", Some("t2"));
        settle_after_close(&ctx, "sp1");

        let dummy_layout = Layout {
            workspace_id: "sp1".into(),
            tab_id: "tb1".into(),
            area: Rect {
                x: 0,
                y: 0,
                width: 200,
                height: 60,
            },
            panes: vec![LayoutPane {
                pane_id: "t1".into(),
                rect: Rect {
                    x: 0,
                    y: 0,
                    width: 20,
                    height: 60,
                },
            }],
            focused_pane_id: None,
            zoomed: false,
        };
        assert_eq!(equalize(&host, dummy_layout).unwrap(), 0);
        assert!(
            !dir.path().join("calls").exists(),
            "after_change, settle_after_close and equalize must make zero host calls without geometry"
        );

        let tile_out = run(&ctx, &host, "sp1", None, false).unwrap();
        assert!(
            tile_out.starts_with("no worker tab changed: could not reach "),
            "{tile_out}"
        );
        assert_eq!(tile_out.lines().count(), 1, "{tile_out}");
        let calls = std::fs::read_to_string(dir.path().join("calls")).unwrap();
        assert!(!calls.contains("app do "), "{calls}");

        let rep = report(&ctx, &host, "sp1").unwrap();
        assert!(rep.contains("sp1"), "{rep}");
        assert!(rep.contains("tb1"), "{rep}");
        assert!(rep.contains("t1") && rep.contains("idle"), "{rep}");
        assert!(rep.contains("t2") && rep.contains("working"), "{rep}");
        assert!(rep.contains("the sizes are not known: "), "{rep}");
    }

    #[cfg(unix)]
    #[test]
    fn the_layout_child_of_a_closed_pane_leaves_no_defunct_child() {
        let dir = tempfile::tempdir().unwrap();
        let (exe, pid_file) = (dir.path().join("horch"), dir.path().join("pid"));
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\necho $$ > '{}'\n",
            pid_file.display()
        );
        assert!(crate::test_support::write_warmed(&exe, &script, &["warm"])
            .status
            .success());
        let env = crate::runtime::MapEnv {
            exe: Some(exe),
            ..crate::runtime::MapEnv::new(dir.path())
        };
        settle_after_close(&RuntimeContext::from_env(&env).unwrap(), "w1");

        let deadline = Instant::now() + Duration::from_secs(120);
        let child = || -> Option<libc::id_t> {
            let pid = std::fs::read_to_string(&pid_file).ok()?;
            pid.trim().parse().ok()
        };
        while child().is_none_or(is_unreaped_child) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let pid = child().expect("the layout child started");
        assert!(!is_unreaped_child(pid), "child {pid} is defunct");
    }

    #[cfg(unix)]
    fn is_unreaped_child(pid: libc::id_t) -> bool {
        // SAFETY: siginfo_t is plain data, and WNOWAIT leaves the child as it is.
        unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            let how = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
            libc::waitid(libc::P_PID, pid, &mut info, how) == 0
        }
    }
}
