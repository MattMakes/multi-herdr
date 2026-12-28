use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::finish::complexity::{self, ClaimedScope, Judged, Scope};
use horch_core::taskledger::finish::Tools;
use horch_core::taskledger::workers;
use horch_core::taskledger::Store;

use super::taskledger::{json, tools, worker_id_opt};
use crate::output;

const NO_TASK_BASE: &str = "main";

pub fn complexity_cmd(ctx: &RuntimeContext, as_json: bool) -> Result<ExitCode> {
    let tools = tools(ctx);
    let claimed = match claimed_scope(ctx, &tools)? {
        Some(claimed) => claimed,
        None => {
            let dir = toplevel(&tools)?;
            eprintln!(
                "horch ledger: no claimed task; judging {} against {NO_TASK_BASE}",
                dir.display()
            );
            ClaimedScope {
                dir,
                base: NO_TASK_BASE.to_string(),
                files: Vec::new(),
            }
        }
    };
    let evidence = tempfile::tempdir()?;
    let scope = Scope {
        tools: &tools,
        dir: &claimed.dir,
        base: &claimed.base,
        files: &claimed.files,
        evidence_dir: evidence.path(),
        seq: 0,
    };
    let judged = complexity::judge(&scope)?;
    report(&judged, as_json)
}

fn claimed_scope(ctx: &RuntimeContext, tools: &Tools) -> Result<Option<ClaimedScope>> {
    let Some(wid) = worker_id_opt(ctx) else {
        return Ok(None);
    };
    Store::read_closed(&ctx.paths.ledger_db, |store| {
        if workers::get(store.conn(), &wid)?.task_id.is_none() {
            return Ok(None);
        }
        complexity::claimed_scope(store.conn(), tools, &wid).map(Some)
    })
}

fn toplevel(tools: &Tools) -> Result<PathBuf> {
    let out = tools
        .git
        .run(Path::new("."), &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(out.trim()))
}

fn report(judged: &Judged, as_json: bool) -> Result<ExitCode> {
    let (status, note, found): (&str, String, &[complexity::Violation]) = match judged {
        Judged::NotApplicable(note) => ("not_applicable", note.to_string(), &[]),
        Judged::Failed(o) => ("failed", o.note.clone(), &[]),
        Judged::Found { found, files, .. } => (
            "analysed",
            format!("{files} files analysed"),
            found.as_slice(),
        ),
    };
    if as_json {
        json(&serde_json::json!({ "status": status, "note": note, "findings": found }))?;
    } else {
        for v in found {
            output::println(&complexity::finding_line(v));
        }
        output::println(&match judged {
            Judged::Failed(_) => note,
            _ => format!("{} findings. {note}", found.len()),
        });
    }
    Ok(ExitCode::from(match (judged, found.is_empty()) {
        (Judged::NotApplicable(_), _) => 2,
        (Judged::Failed(_), _) | (_, false) => 1,
        _ => 0,
    }))
}
