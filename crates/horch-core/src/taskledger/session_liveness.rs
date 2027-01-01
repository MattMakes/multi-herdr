use std::time::SystemTime;

use crate::procid::Identity;
use crate::runtime::Backend;
use crate::workspace::model::Pane;

use super::workers::Worker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    ProcessGone,
    PidReused,
    BeforeBoot,
    PaneHoldsAnotherSession,
    ProcessUnreadable,
    PanesUnreadable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Running {
        workspace_id: String,
        pane_id: String,
        backend: Backend,
    },
    RunningWithoutWindow {
        pid: u32,
        started: u64,
    },
    Interrupted {
        reason: Reason,
    },
    Unknown {
        reason: Reason,
    },
}

pub trait Evidence {
    fn boot_time(&self) -> Option<SystemTime>;
    fn started_at(&self, started: u64) -> Option<SystemTime>;
    fn process(&self, pid: u32, started: Option<u64>) -> Identity;
    fn pid_alive(&self, pid: u32) -> bool;
    fn panes(&self, backend: Backend) -> anyhow::Result<Vec<Pane>>;
}

pub struct Os<'a> {
    pub panes: &'a dyn Fn(Backend) -> anyhow::Result<Vec<Pane>>,
}

impl Evidence for Os<'_> {
    fn boot_time(&self) -> Option<SystemTime> {
        crate::procid::boot_time()
    }

    fn started_at(&self, started: u64) -> Option<SystemTime> {
        crate::procid::started_time(started)
    }

    fn process(&self, pid: u32, started: Option<u64>) -> Identity {
        crate::procid::identity(pid, started)
    }

    fn pid_alive(&self, pid: u32) -> bool {
        crate::fsx::pid_alive(pid)
    }

    fn panes(&self, backend: Backend) -> anyhow::Result<Vec<Pane>> {
        (self.panes)(backend)
    }
}

pub fn of(session: &Worker, evidence: &dyn Evidence) -> State {
    let panes = evidence.panes(session.backend);
    let panes = panes.as_deref().ok();
    let matching = matching_pane(session, panes.unwrap_or_default());
    if let Some(pane) = matching {
        return running(session, pane);
    }
    let process = recorded_process(session, evidence);
    classify_process(session, process, panes).unwrap_or_else(unknown)
}

fn matching_pane<'a>(session: &Worker, panes: &'a [Pane]) -> Option<&'a Pane> {
    let session_id = session.session_id.as_deref()?;
    let expected = Some(session_id);
    let recorded = session.pane_id.as_deref();
    let matches_session = |pane: &&Pane| pane.agent_session_id().as_deref() == expected;
    let prefer_recorded = |pane: &&Pane| Some(pane.pane_id.as_str()) != recorded;
    let matching = panes.iter().filter(matches_session);
    matching.min_by_key(prefer_recorded)
}

fn classify_process(
    session: &Worker,
    process: Result<LiveProcess, Reason>,
    panes: Option<&[Pane]>,
) -> Result<State, Reason> {
    let process_unreadable = matches!(process, Err(Reason::ProcessUnreadable));
    if process_unreadable {
        return Err(Reason::ProcessUnreadable);
    }
    let panes = panes.ok_or(Reason::PanesUnreadable)?;
    let classify = |process| classify_pane(session, panes, process);
    let state = process.map_or_else(interrupted, classify);
    Ok(state)
}

fn classify_pane(session: &Worker, panes: &[Pane], process: LiveProcess) -> State {
    let pane = recorded_pane(session, panes);
    let LiveProcess { pid, started } = process;
    let without_window = State::RunningWithoutWindow { pid, started };
    let Some(pane) = pane else {
        return without_window;
    };
    if pane.agent_session_id().is_some() {
        return interrupted(Reason::PaneHoldsAnotherSession);
    }
    running(session, pane)
}

fn recorded_pane<'a>(session: &Worker, panes: &'a [Pane]) -> Option<&'a Pane> {
    let recorded = session.pane_id.as_deref()?;
    let pane = panes.iter().find(|pane| pane.pane_id == recorded)?;
    let has_window = session.backend != Backend::Hc || pane.agent.is_some();
    has_window.then_some(pane)
}

fn unknown(reason: Reason) -> State {
    State::Unknown { reason }
}

fn interrupted(reason: Reason) -> State {
    State::Interrupted { reason }
}

fn running(session: &Worker, pane: &Pane) -> State {
    State::Running {
        workspace_id: pane
            .workspace_id
            .as_ref()
            .or(session.workspace_id.as_ref())
            .cloned()
            .unwrap_or_default(),
        pane_id: pane.pane_id.clone(),
        backend: session.backend,
    }
}

struct LiveProcess {
    pid: u32,
    started: u64,
}

fn recorded_process(session: &Worker, evidence: &dyn Evidence) -> Result<LiveProcess, Reason> {
    let recorded_pid = session.agent_pid.ok_or(Reason::ProcessGone)?;
    let pid = u32::try_from(recorded_pid).or(Err(Reason::ProcessGone))?;
    let recorded_start = session.agent_started;
    let started = recorded_start.and_then(|time| u64::try_from(time).ok());
    let Some(started) = started else {
        return Err(process_failure(pid, evidence, Reason::ProcessUnreadable));
    };
    process_with_start(pid, started, evidence)
}

fn process_with_start(
    pid: u32,
    started: u64,
    evidence: &dyn Evidence,
) -> Result<LiveProcess, Reason> {
    let identity = evidence.process(pid, Some(started));
    if identity == Identity::Same {
        return Ok(LiveProcess { pid, started });
    }
    let reused = (identity == Identity::Gone).then_some(Reason::PidReused);
    let if_alive = reused.unwrap_or(Reason::ProcessUnreadable);
    let reason = process_failure(pid, evidence, if_alive);
    if reason != Reason::ProcessUnreadable && starts_before_boot(started, evidence) {
        return Err(Reason::BeforeBoot);
    }
    Err(reason)
}

fn starts_before_boot(started: u64, evidence: &dyn Evidence) -> bool {
    let started_at = evidence.started_at(started);
    let boot_time = evidence.boot_time();
    let start_and_boot = started_at.zip(boot_time);
    start_and_boot.is_some_and(|(start, boot)| start < boot)
}

fn process_failure(pid: u32, evidence: &dyn Evidence, if_alive: Reason) -> Reason {
    let alive = evidence.pid_alive(pid);
    if alive {
        return if_alive;
    }
    Reason::ProcessGone
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn at(second: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(second)
    }

    fn worker(backend: Backend) -> Worker {
        Worker {
            worker_id: "w1".into(),
            run_id: Some("r1".into()),
            project_root: None,
            kind: "orchestrator".into(),
            persona: Some("orchestrator".into()),
            role: Some("orchestrator".into()),
            harness: Some("claude".into()),
            model: None,
            effort: None,
            host: None,
            workspace_id: Some("w1".into()),
            pane_id: Some("p1".into()),
            supervisor_pid: None,
            supervisor_started: None,
            agent_pid: Some(4242),
            agent_started: Some(1_000),
            previous_worker_id: None,
            resumed_from_session: None,
            session_id: Some("s1".into()),
            transcript_path: None,
            legacy_record_id: None,
            last_checkin_at: None,
            last_progress_at: None,
            last_progress_source: None,
            stall_rounds: 0,
            task_id: None,
            attempt: None,
            status: "working".into(),
            exit_code: None,
            end_reason: None,
            summary: None,
            origin: "native".into(),
            spawned_at: None,
            started_at: None,
            claimed_at: None,
            ended_at: None,
            handoff_path: None,
            target_task_id: None,
            backend,
            controller_worker_id: None,
            brief_path: None,
            requested_persona: None,
            substituted_from: None,
            substitution_reason: None,
        }
    }

    fn pane(id: &str, session: Option<&str>) -> Pane {
        Pane {
            pane_id: id.into(),
            workspace_id: Some("w1".into()),
            tab_id: None,
            agent_session: session.map(|s| serde_json::Value::String(s.into())),
            agent: Some("claude".into()),
            agent_status: None,
            state_change_seq: None,
        }
    }

    struct Facts {
        boot: Option<SystemTime>,
        started: Option<SystemTime>,
        process: Identity,
        alive: bool,
        panes: Vec<Pane>,
        panes_readable: bool,
    }

    impl Facts {
        fn new() -> Self {
            Self {
                boot: Some(at(1_000)),
                started: Some(at(1_500)),
                process: Identity::Same,
                alive: true,
                panes: vec![pane("p1", None)],
                panes_readable: true,
            }
        }
    }

    impl Evidence for Facts {
        fn boot_time(&self) -> Option<SystemTime> {
            self.boot
        }

        fn started_at(&self, _started: u64) -> Option<SystemTime> {
            self.started
        }

        fn process(&self, _pid: u32, _started: Option<u64>) -> Identity {
            self.process
        }

        fn pid_alive(&self, _pid: u32) -> bool {
            self.alive
        }

        fn panes(&self, _backend: Backend) -> anyhow::Result<Vec<Pane>> {
            anyhow::ensure!(self.panes_readable, "pane list unavailable");
            Ok(self.panes.clone())
        }
    }

    fn running(workspace: &str, pane: &str, backend: Backend) -> State {
        State::Running {
            workspace_id: workspace.into(),
            pane_id: pane.into(),
            backend,
        }
    }

    #[test]
    fn rule_1_an_open_pane_holding_the_session_is_running() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.process = Identity::Gone;
        facts.alive = false;
        facts.started = Some(at(500));
        facts.panes = vec![pane("p9", Some("s1"))];
        assert_eq!(of(&session, &facts), running("w1", "p9", Backend::Herdr));
    }

    #[test]
    fn a_restored_pane_can_keep_its_id() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            process: Identity::Gone,
            alive: false,
            panes: vec![pane("p1", Some("s1"))],
            ..Facts::new()
        };
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Herdr));
    }

    #[test]
    fn a_restored_pane_can_move_to_another_workspace() {
        let session = worker(Backend::Herdr);
        let mut restored = pane("p9", Some("s1"));
        restored.workspace_id = Some("w9".into());
        let facts = Facts {
            process: Identity::Gone,
            alive: false,
            panes: vec![restored],
            ..Facts::new()
        };
        assert_eq!(of(&session, &facts), running("w9", "p9", Backend::Herdr));
    }

    #[test]
    fn the_recorded_pane_wins_when_two_panes_hold_the_session() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            panes: vec![pane("p9", Some("s1")), pane("p1", Some("s1"))],
            ..Facts::new()
        };
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Herdr));
    }

    #[test]
    fn the_first_match_wins_when_neither_pane_is_recorded() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            panes: vec![pane("p9", Some("s1")), pane("p8", Some("s1"))],
            ..Facts::new()
        };
        assert_eq!(of(&session, &facts), running("w1", "p9", Backend::Herdr));
    }

    #[test]
    fn two_missing_session_ids_do_not_match() {
        let mut session = worker(Backend::Herdr);
        session.session_id = None;
        let facts = Facts {
            process: Identity::Gone,
            alive: false,
            panes: vec![pane("p9", None)],
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::ProcessGone
            }
        );
    }

    #[test]
    fn two_empty_session_ids_do_not_match() {
        let mut session = worker(Backend::Herdr);
        session.session_id = Some(String::new());
        let facts = Facts {
            process: Identity::Gone,
            alive: false,
            panes: vec![pane("p9", Some(""))],
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::ProcessGone
            }
        );
    }

    #[test]
    fn rule_1_ignores_a_pane_that_holds_another_session() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.panes = vec![pane("p9", Some("other")), pane("p1", Some("s1"))];
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Herdr));
    }

    #[test]
    fn rule_2_a_live_process_and_its_open_pane_naming_the_session_is_running() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.panes = vec![pane("p1", Some("s1"))];
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Herdr));
    }

    #[test]
    fn rule_2_a_live_process_and_its_open_pane_naming_none_is_running() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.panes = vec![pane("p1", None)];
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Herdr));
    }

    #[test]
    fn rule_2_an_hc_pane_with_its_agent_is_running() {
        let session = worker(Backend::Hc);
        let mut facts = Facts::new();
        let mut p = pane("p1", None);
        p.agent = Some("claude-code".into());
        facts.panes = vec![p];
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Hc));
    }

    #[test]
    fn rule_3_a_live_process_with_no_pane_runs_without_a_window() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.panes = vec![];
        assert_eq!(
            of(&session, &facts),
            State::RunningWithoutWindow {
                pid: 4242,
                started: 1_000,
            }
        );
    }

    #[test]
    fn an_hc_pane_with_no_agent_is_no_window() {
        let session = worker(Backend::Hc);
        let mut facts = Facts::new();
        let mut p = pane("p1", None);
        p.agent = None;
        facts.panes = vec![p];
        assert_eq!(
            of(&session, &facts),
            State::RunningWithoutWindow {
                pid: 4242,
                started: 1_000,
            }
        );
    }

    #[test]
    fn rule_4_a_dead_process_is_interrupted() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.process = Identity::Gone;
        facts.alive = false;
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::ProcessGone
            }
        );
    }

    #[test]
    fn rule_4_a_reused_pid_is_interrupted() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.process = Identity::Gone;
        facts.alive = true;
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::PidReused
            }
        );
    }

    #[test]
    fn a_gone_process_started_before_the_boot_is_interrupted() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            started: Some(at(500)),
            process: Identity::Gone,
            alive: false,
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::BeforeBoot
            }
        );
    }

    #[test]
    fn a_verified_process_started_before_the_reported_boot_is_running() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            started: Some(at(500)),
            ..Facts::new()
        };
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Herdr));
    }

    #[test]
    fn an_unverified_live_pid_started_before_the_reported_boot_is_unknown() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            started: Some(at(500)),
            process: Identity::Unknown,
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Unknown {
                reason: Reason::ProcessUnreadable
            }
        );
    }

    #[test]
    fn rule_4_a_pane_holding_another_session_is_interrupted() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.panes = vec![pane("p1", Some("other"))];
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::PaneHoldsAnotherSession
            }
        );
    }

    #[test]
    fn a_live_pid_with_unreadable_identity_is_unknown() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            process: Identity::Unknown,
            started: None,
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Unknown {
                reason: Reason::ProcessUnreadable,
            }
        );
    }

    #[test]
    fn a_gone_pid_with_unreadable_identity_is_interrupted() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            process: Identity::Unknown,
            alive: false,
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::ProcessGone
            }
        );
    }

    #[test]
    fn a_live_pid_without_a_recorded_start_is_unknown() {
        let mut session = worker(Backend::Herdr);
        session.agent_started = None;
        let facts = Facts::new();
        assert_eq!(
            of(&session, &facts),
            State::Unknown {
                reason: Reason::ProcessUnreadable
            }
        );
    }

    #[test]
    fn a_gone_pid_without_a_recorded_start_is_interrupted() {
        let mut session = worker(Backend::Herdr);
        session.agent_started = None;
        let facts = Facts {
            alive: false,
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::ProcessGone
            }
        );
    }

    #[test]
    fn unreadable_boot_still_allows_a_verified_process() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            boot: None,
            ..Facts::new()
        };
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Herdr));
    }

    #[test]
    fn an_unconvertible_start_still_allows_a_verified_process() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            started: None,
            ..Facts::new()
        };
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Herdr));
    }

    #[test]
    fn an_unreadable_pane_list_with_a_verified_process_is_unknown() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            panes_readable: false,
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Unknown {
                reason: Reason::PanesUnreadable
            }
        );
    }

    #[test]
    fn an_unreadable_pane_list_can_hide_a_restored_session() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            process: Identity::Gone,
            alive: false,
            panes: vec![pane("p9", Some("s1"))],
            panes_readable: false,
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Unknown {
                reason: Reason::PanesUnreadable
            }
        );
    }

    #[test]
    fn an_unknown_process_takes_priority_over_an_unreadable_list() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            process: Identity::Unknown,
            panes_readable: false,
            ..Facts::new()
        };
        assert_eq!(
            of(&session, &facts),
            State::Unknown {
                reason: Reason::ProcessUnreadable
            }
        );
    }

    #[test]
    fn a_matching_pane_takes_priority_over_an_unknown_process() {
        let session = worker(Backend::Herdr);
        let facts = Facts {
            process: Identity::Unknown,
            panes: vec![pane("p1", Some("s1"))],
            ..Facts::new()
        };
        assert_eq!(of(&session, &facts), running("w1", "p1", Backend::Herdr));
    }

    #[test]
    fn rule_4_a_session_without_a_recorded_process_is_interrupted() {
        let mut session = worker(Backend::Herdr);
        session.agent_pid = None;
        let facts = Facts::new();
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::ProcessGone
            }
        );
    }

    #[test]
    fn os_evidence_lists_the_backend_once() {
        let mut session = worker(Backend::Herdr);
        session.agent_pid = None;
        let calls = std::cell::Cell::new(0);
        let list = |backend| {
            assert_eq!(backend, Backend::Herdr);
            calls.set(calls.get() + 1);
            Ok(vec![pane("p9", Some("s1"))])
        };
        let os = Os { panes: &list };
        assert_eq!(of(&session, &os), running("w1", "p9", Backend::Herdr));
        assert_eq!(calls.get(), 1);
    }
}
