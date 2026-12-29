use std::path::PathBuf;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use super::warn_err;
use crate::messaging::message::strip_done_prefix;
use crate::workspace::client::WorkspaceClient;
use crate::workspace::model::Pane;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportTarget {
    Orchestrator,
    None,
}

#[derive(Debug, Clone)]
pub struct DoneRequest<'a> {
    pub record_id: &'a str,
    pub role: &'a str,
    pub pane: &'a str,
    pub workspace: Option<&'a str>,
    pub summary: &'a str,
    pub report_to: ReportTarget,
    pub unlanded: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimLine {
    pub branch: String,
    pub short_sha: String,
    pub ahead: usize,
    pub base: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportStatus {
    Delivered,
    Queued(String),
}

pub trait DoneSteps {
    fn open_claims(&self, _record_id: &str) -> Result<Vec<ClaimLine>> {
        Ok(Vec::new())
    }
    fn mark_unlanded(&self, _record_id: &str, _reason: &str) -> Result<Vec<ClaimLine>> {
        Ok(Vec::new())
    }
    fn unregistered(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
    fn task(&self) -> Option<&str> {
        None
    }
    fn mark_done(&self, record_id: &str, summary: &str) -> Result<()>;
    fn queue_report(&self, line: &str) -> Result<()>;
    fn push_report(&self) -> ReportStatus {
        ReportStatus::Delivered
    }
    fn after_mark_done(&self) {}
    fn recorded(&self, _record_id: &str) -> Result<bool> {
        Ok(false)
    }
    fn report_failed(&self, _record_id: &str, _error: &str) {}
    fn report_queued(&self, _record_id: &str, _error: &str) {}
    fn unregister(&self, workspace: &str, role: &str);
    fn try_unregister(&self, workspace: &str, role: &str) -> Result<()> {
        self.unregister(workspace, role);
        Ok(())
    }
    fn settle(&self, workspace: &str);
    fn record_session(&self, _workspace: &str, _role: &str, _record_id: &str) -> Result<()> {
        Ok(())
    }
    fn record_run(&self, _record_id: &str) -> Result<()> {
        Ok(())
    }
    fn closes_later(&self, _pane: &str) -> bool {
        false
    }
    fn close_failed(&self, _pane: &str, _error: &anyhow::Error) {}
}

pub fn done(ws: &dyn WorkspaceClient, steps: &dyn DoneSteps, req: &DoneRequest) -> Result<()> {
    if is_recorded(steps, req.record_id) {
        eprintln!("horch done: an earlier horch done recorded this summary; closing the pane");
    } else {
        report_and_record(steps, req)?;
    }
    close(ws, steps, req)
}

fn is_recorded(steps: &dyn DoneSteps, record_id: &str) -> bool {
    steps.recorded(record_id).unwrap_or_else(|error| {
        eprintln!(
            "horch done: could not read if an earlier horch done recorded this summary \
             ({error:#}); reporting it now"
        );
        false
    })
}

fn report_and_record(steps: &dyn DoneSteps, req: &DoneRequest) -> Result<()> {
    let open = steps.open_claims(req.record_id)?;
    refuse_open_claims(&open, req.unlanded)?;
    let summary = done_summary(req, &open, unregistered_entries(steps));
    queue_done_report(steps, req, &summary)?;
    if let Some(reason) = req.unlanded {
        steps.mark_unlanded(req.record_id, reason)?;
    }
    steps
        .mark_done(req.record_id, &summary)
        .inspect_err(|_| note_unrecorded(req))?;
    steps.after_mark_done();
    if req.report_to == ReportTarget::Orchestrator {
        note_queued(steps, req, steps.push_report());
    }
    Ok(())
}

fn describe_claim(claim: &ClaimLine) -> String {
    format!(
        "{} at {} ({} commits ahead of {}), worktree {}",
        claim.branch,
        claim.short_sha,
        claim.ahead,
        claim.base,
        claim.path.display()
    )
}

fn refuse_open_claims(open: &[ClaimLine], unlanded: Option<&str>) -> Result<()> {
    if open.is_empty() || unlanded.is_some() {
        return Ok(());
    }
    let claims = open
        .iter()
        .map(describe_claim)
        .collect::<Vec<_>>()
        .join("\n");
    bail!(
        "horch done refused because this record has an open worktree claim:\n{claims}\n\
         Run: horch worktree land\n\
         If it cannot land: horch done --unlanded \"<reason>\" \"<summary>\""
    );
}

fn unregistered_entries(steps: &dyn DoneSteps) -> Vec<String> {
    steps.unregistered().unwrap_or_else(|error| {
        eprintln!("horch done: could not inspect unregistered worktrees ({error:#})");
        Vec::new()
    })
}

fn done_summary(req: &DoneRequest, open: &[ClaimLine], unregistered: Vec<String>) -> String {
    let mut summary = strip_done_prefix(req.summary, req.role).to_owned();
    if let Some(reason) = req.unlanded {
        for claim in open {
            summary.push_str(&format!(" | UNLANDED: {}: {reason}", describe_claim(claim)));
        }
    }
    for entry in unregistered {
        summary.push_str(&format!(" | UNREGISTERED: {entry}"));
    }
    summary
}

fn queue_done_report(steps: &dyn DoneSteps, req: &DoneRequest, summary: &str) -> Result<()> {
    if req.report_to != ReportTarget::Orchestrator {
        return Ok(());
    }
    let task = steps.task().map(|t| format!("{t}: ")).unwrap_or_default();
    steps
        .queue_report(&format!("[{}] DONE: {task}{summary}", req.role))
        .inspect_err(|e| steps.report_failed(req.record_id, &format!("{e:#}")))
        .map_err(|e| {
            e.context(
                "horch done: the report did not reach the orchestrator.\n\
                 This pane stays open. The record is not done. Your role stays registered.\n\
                 Fix the cause if you can, then run the same horch done command again.\n\
                 If it fails again, record your summary with horch note and end your turn.\n\
                 Do not close this pane.\n\
                 The cause",
            )
        })
}

fn note_unrecorded(req: &DoneRequest) {
    if req.report_to == ReportTarget::Orchestrator {
        eprintln!(
            "horch done: the report is queued for the orchestrator, but the record is not done. \
             This pane stays open"
        );
    }
}

fn note_queued(steps: &dyn DoneSteps, req: &DoneRequest, status: ReportStatus) {
    if let ReportStatus::Queued(cause) = status {
        eprintln!("horch done: queued, not yet acknowledged ({cause}); redelivered until horch inbox reads it");
        steps.report_queued(req.record_id, &cause);
    }
}

const HERDR_UNREACHABLE: &str =
    "herdr is unreachable: the summary is recorded, but this pane may still be open";

fn close(ws: &dyn WorkspaceClient, steps: &dyn DoneSteps, req: &DoneRequest) -> Result<()> {
    let (pane, unreachable) = lookup_pane(ws, req.pane);
    let workspace = req
        .workspace
        .map(str::to_owned)
        .or_else(|| pane.as_ref().and_then(|p| p.workspace_id.clone()));
    let workspace = match (workspace, &pane) {
        (Some(workspace), _) => Some(workspace),
        (None, Some(_)) => bail!("could not resolve this pane's workspace"),
        (None, None) => None,
    };

    if let Some(workspace) = &workspace {
        if let Err(e) = steps.record_session(workspace, req.role, req.record_id) {
            eprintln!("horch done: could not record the session id ({e:#}); shutting down anyway");
        }
        warn_err(steps.try_unregister(workspace, req.role), "horch done");

        steps.settle(workspace);
    }

    warn_err(
        steps.record_run(req.record_id),
        "horch: NOTE: fleet run row not written",
    );

    let pane = pane.filter(|p| !steps.closes_later(&p.pane_id));
    close_pane(ws, pane, unreachable).inspect_err(|e| steps.close_failed(req.pane, e))
}

fn lookup_pane(ws: &dyn WorkspaceClient, pane: &str) -> (Option<Pane>, Option<anyhow::Error>) {
    match ws.pane_get(pane) {
        Ok(pane) => (Some(pane), None),
        Err(e) if !ws.server_reachable() => {
            eprintln!(
                "horch done: herdr is unreachable ({e:#}); the summary is recorded, \
                 but this pane may still be open"
            );
            (None, Some(e))
        }
        Err(e) => {
            eprintln!("horch done: this pane is gone ({e:#}); it is closed already");
            (None, None)
        }
    }
}

fn close_pane(
    ws: &dyn WorkspaceClient,
    pane: Option<Pane>,
    unreachable: Option<anyhow::Error>,
) -> Result<()> {
    match (unreachable, pane) {
        (Some(e), _) => Err(e.context(HERDR_UNREACHABLE)),
        (None, None) => Ok(()),
        (None, Some(pane)) => match ws.pane_close(&pane.pane_id) {
            Err(e) => closed_or(ws, &pane.pane_id, e),
            Ok(_) => Ok(()),
        },
    }
}

fn closed_or(ws: &dyn WorkspaceClient, pane_id: &str, e: anyhow::Error) -> Result<()> {
    if ws.pane_get(pane_id).is_ok() {
        Err(e)
    } else if !ws.server_reachable() {
        Err(e.context(HERDR_UNREACHABLE))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
