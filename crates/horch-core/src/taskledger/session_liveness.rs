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
    ProcessUnknown,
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
}

pub trait Evidence {
    fn boot_time(&self) -> Option<SystemTime>;
    fn started_at(&self, started: u64) -> Option<SystemTime>;
    fn process(&self, pid: u32, started: Option<u64>) -> Identity;
    fn pid_alive(&self, pid: u32) -> bool;
    fn pane(&self, backend: Backend, pane_id: &str) -> Option<Pane>;
    fn panes(&self, backend: Backend, workspace_id: &str) -> Vec<Pane>;
}

pub struct Os<'a> {
    pub pane: &'a dyn Fn(Backend, &str) -> Option<Pane>,
    pub panes: &'a dyn Fn(Backend, &str) -> Vec<Pane>,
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

    fn pane(&self, backend: Backend, pane_id: &str) -> Option<Pane> {
        (self.pane)(backend, pane_id)
    }

    fn panes(&self, backend: Backend, workspace_id: &str) -> Vec<Pane> {
        (self.panes)(backend, workspace_id)
    }
}

pub fn of(session: &Worker, evidence: &dyn Evidence) -> State {
    let backend = session.backend;
    let workspace = session.workspace_id.as_deref();
    if let (Some(session_id), Some(workspace)) = (session.session_id.as_deref(), workspace) {
        if let Some(pane) = evidence
            .panes(backend, workspace)
            .into_iter()
            .filter(|pane| Some(pane.pane_id.as_str()) != session.pane_id.as_deref())
            .find(|pane| pane.agent_session_id().as_deref() == Some(session_id))
        {
            return State::Running {
                workspace_id: pane.workspace_id.unwrap_or_else(|| workspace.to_owned()),
                pane_id: pane.pane_id,
                backend,
            };
        }
    }
    let pid = session.agent_pid.and_then(|p| u32::try_from(p).ok());
    let started = session.agent_started.and_then(|s| u64::try_from(s).ok());
    let (Some(pid), Some(started)) = (pid, started) else {
        return State::Interrupted {
            reason: Reason::ProcessGone,
        };
    };
    if let (Some(boot), Some(process_start)) = (evidence.boot_time(), evidence.started_at(started))
    {
        if process_start < boot {
            return State::Interrupted {
                reason: Reason::BeforeBoot,
            };
        }
    }
    match evidence.process(pid, Some(started)) {
        Identity::Same => {}
        Identity::Gone => {
            let reason = if evidence.pid_alive(pid) {
                Reason::PidReused
            } else {
                Reason::ProcessGone
            };
            return State::Interrupted { reason };
        }
        Identity::Unknown => {
            return State::Interrupted {
                reason: Reason::ProcessUnknown,
            };
        }
    }
    let pane = session
        .pane_id
        .as_deref()
        .and_then(|pane_id| evidence.pane(backend, pane_id))
        .filter(|pane| backend != Backend::Hc || pane.agent.is_some());
    let Some(pane) = pane else {
        return State::RunningWithoutWindow { pid, started };
    };
    if let Some(pane_session) = pane.agent_session_id() {
        if Some(pane_session.as_str()) != session.session_id.as_deref() {
            return State::Interrupted {
                reason: Reason::PaneHoldsAnotherSession,
            };
        }
    }
    State::Running {
        workspace_id: pane
            .workspace_id
            .or_else(|| session.workspace_id.clone())
            .unwrap_or_default(),
        pane_id: pane.pane_id,
        backend,
    }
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
    }

    impl Facts {
        fn new() -> Self {
            Self {
                boot: Some(at(1_000)),
                started: Some(at(1_500)),
                process: Identity::Same,
                alive: true,
                panes: vec![pane("p1", None)],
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

        fn pane(&self, _backend: Backend, pane_id: &str) -> Option<Pane> {
            self.panes.iter().find(|p| p.pane_id == pane_id).cloned()
        }

        fn panes(&self, _backend: Backend, workspace_id: &str) -> Vec<Pane> {
            self.panes
                .iter()
                .filter(|p| p.workspace_id.as_deref() == Some(workspace_id))
                .cloned()
                .collect()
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
        assert_eq!(
            of(&session, &facts),
            running("w1", "p9", Backend::Herdr)
        );
    }

    #[test]
    fn rule_1_ignores_a_pane_that_holds_another_session() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.panes = vec![pane("p9", Some("other")), pane("p1", Some("s1"))];
        assert_eq!(
            of(&session, &facts),
            running("w1", "p1", Backend::Herdr)
        );
    }

    #[test]
    fn rule_2_a_live_process_and_its_open_pane_naming_the_session_is_running() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.panes = vec![pane("p1", Some("s1"))];
        assert_eq!(
            of(&session, &facts),
            running("w1", "p1", Backend::Herdr)
        );
    }

    #[test]
    fn rule_2_a_live_process_and_its_open_pane_naming_none_is_running() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.panes = vec![pane("p1", None)];
        assert_eq!(
            of(&session, &facts),
            running("w1", "p1", Backend::Herdr)
        );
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
    fn rule_4_a_process_started_before_the_boot_is_interrupted() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.started = Some(at(500));
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::BeforeBoot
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
    fn rule_4_an_unknown_process_is_interrupted() {
        let session = worker(Backend::Herdr);
        let mut facts = Facts::new();
        facts.process = Identity::Unknown;
        assert_eq!(
            of(&session, &facts),
            State::Interrupted {
                reason: Reason::ProcessUnknown
            }
        );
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
    fn os_evidence_reads_the_panes_it_is_given() {
        let pane = pane("p1", Some("s1"));
        let get = |_: Backend, id: &str| (id == "p1").then(|| pane.clone());
        let list = |_: Backend, workspace: &str| {
            if workspace == "w1" {
                vec![pane.clone()]
            } else {
                vec![]
            }
        };
        let os = Os {
            pane: &get,
            panes: &list,
        };
        assert_eq!(os.pane(Backend::Herdr, "p1").unwrap().pane_id, "p1");
        assert!(os.pane(Backend::Herdr, "p2").is_none());
        assert_eq!(os.panes(Backend::Herdr, "w1").len(), 1);
        assert!(os.panes(Backend::Herdr, "w2").is_empty());
    }
}
