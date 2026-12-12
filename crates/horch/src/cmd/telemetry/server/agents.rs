use std::time::Duration;

use horch_core::execution::legacy::Record;
use horch_core::runtime::Backend;
use horch_core::telemetry::collect::LiveRow;
use horch_core::telemetry::query::{agent_rows, agent_workspaces, SeenPane};
use horch_core::workspace::host::PaneHost;
use serde::Deserialize;
use serde_json::json;

use super::{snapshot, Ctx, Reply};

const HOST_WAIT: Duration = Duration::from_secs(3);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FocusBody {
    record_id: String,
}

fn host(ctx: &Ctx, backend: Backend) -> PaneHost {
    PaneHost::for_backend(&ctx.runtime, backend).with_timeout(HOST_WAIT)
}

fn live_sessions(ctx: &Ctx) -> (Vec<LiveRow>, Vec<Record>) {
    let shared = snapshot::read(ctx);
    let live = shared.snapshot.live.clone();
    let records = shared
        .records
        .iter()
        .filter(|r| live.iter().any(|row| row.record_id == r.record_id))
        .cloned()
        .collect();
    (live, records)
}

fn seen_in(ctx: &Ctx, backend: Backend, workspace: &str) -> Vec<SeenPane> {
    host(ctx, backend)
        .pane_list(workspace)
        .unwrap_or_default()
        .into_iter()
        .map(|pane| SeenPane {
            backend,
            pane_id: pane.pane_id,
            agent_status: pane.agent_status,
        })
        .collect()
}

pub fn list(ctx: &Ctx) -> Reply {
    let (live, records) = live_sessions(ctx);
    let seen: Vec<SeenPane> = agent_workspaces(&live, &records)
        .iter()
        .flat_map(|(backend, workspace)| seen_in(ctx, *backend, workspace))
        .collect();
    Reply::json(200, &json!({ "rows": agent_rows(&live, &records, &seen) }))
}

pub fn focus(ctx: &Ctx, body: &[u8]) -> Reply {
    let Ok(request) = serde_json::from_slice::<FocusBody>(body) else {
        return Reply::error(400, "invalid request body: give 1 record_id");
    };
    let (_, records) = live_sessions(ctx);
    let Some(record) = records.iter().find(|r| r.record_id == request.record_id) else {
        return Reply::error(404, &format!("no live session `{}`", request.record_id));
    };
    let Some(pane) = record.pane_id.as_deref() else {
        return Reply::error(409, "this session recorded no pane");
    };
    match host(ctx, record.backend).agent_focus(pane) {
        Ok(()) => Reply::json(
            200,
            &json!({ "ok": true, "pane_id": pane, "backend": record.backend }),
        ),
        Err(e) => {
            eprintln!("horch telemetry: focus of pane {pane} failed: {e:#}");
            Reply::error(
                502,
                &format!("the pane host did not focus pane {pane}: {e:#}"),
            )
        }
    }
}
