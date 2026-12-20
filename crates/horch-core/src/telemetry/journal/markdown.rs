use super::{time, FleetEntry, JournalDay, OperatorEntry, RunGroup, SummarySource};
use crate::telemetry::hooks::HookHarness;

const NONE: &str = "-";

fn dash(value: Option<&str>) -> &str {
    value.unwrap_or(NONE)
}

fn joined(items: &[String]) -> String {
    if items.is_empty() {
        return NONE.to_string();
    }
    items.join(", ")
}

fn harness(h: HookHarness) -> &'static str {
    match h {
        HookHarness::Claude => "claude",
        HookHarness::Codex => "codex",
        HookHarness::Antigravity => "antigravity",
        HookHarness::Pi => "pi",
    }
}

fn list(out: &mut String, lines: Vec<String>) {
    if lines.is_empty() {
        out.push_str("- none\n");
    }
    for line in lines {
        out.push_str(&line);
        out.push('\n');
    }
}

impl JournalDay {
    fn clock(&self, stamp: Option<&str>) -> String {
        let Some(at) = stamp.and_then(time) else {
            return NONE.to_string();
        };
        let local = at.with_timezone(&self.zone);
        let format = if local.date_naive() == self.day {
            "%H:%M"
        } else {
            "%Y-%m-%d %H:%M"
        };
        local.format(format).to_string()
    }

    fn until(&self, in_flight: bool, ended_at: Option<&str>) -> String {
        if in_flight {
            return "in flight".to_string();
        }
        self.clock(ended_at)
    }

    fn name(e: &FleetEntry) -> String {
        match &e.task_id {
            Some(id) => format!("**{id}** {}", e.title),
            None => format!("**{}**", e.title),
        }
    }

    fn who(e: &FleetEntry) -> String {
        format!(
            "{} ({})",
            dash(e.role.as_deref()),
            dash(e.harness.as_deref())
        )
    }

    fn fleet_live(&self, e: &FleetEntry) -> String {
        let live = e.live.as_ref();
        format!(
            "- {} · {} · sessions {} · started {} · last hook {} · last tool {} · progress: {}",
            Self::name(e),
            Self::who(e),
            joined(&e.session_ids),
            self.clock(e.started_at.as_deref()),
            self.clock(live.and_then(|l| l.last_hook_at.as_deref())),
            dash(live.and_then(|l| l.last_tool_name.as_deref())),
            dash(live.and_then(|l| l.progress_line.as_deref())),
        )
    }

    fn operator_live(&self, o: &OperatorEntry) -> String {
        let live = o.live.as_ref();
        format!(
            "- **{}** {} · {} · started {} · last hook {} · last tool {} · prompt: {}",
            o.session_id,
            harness(o.harness),
            dash(o.project.as_deref()),
            self.clock(Some(&o.started_at)),
            self.clock(live.and_then(|l| l.last_hook_at.as_deref())),
            dash(live.and_then(|l| l.last_tool_name.as_deref())),
            dash(live.and_then(|l| l.prompt_line.as_deref())),
        )
    }

    fn fleet_line(&self, e: &FleetEntry) -> String {
        format!(
            "- {} · {} · {} - {} · {} · sessions {} · {}",
            Self::name(e),
            e.status,
            self.clock(e.started_at.as_deref()),
            self.until(e.in_flight, e.ended_at.as_deref()),
            Self::who(e),
            joined(&e.session_ids),
            dash(e.summary.as_deref()),
        )
    }

    fn operator_line(&self, o: &OperatorEntry) -> String {
        let note = match o.summary_source {
            SummarySource::Model => "",
            SummarySource::PromptFallback => " (first prompt)",
            SummarySource::Pending => " (summary pending)",
        };
        format!(
            "- **{}** {} · {} · {} - {} · {}{note}",
            o.session_id,
            harness(o.harness),
            dash(o.project.as_deref()),
            self.clock(Some(&o.started_at)),
            self.until(o.in_flight, o.ended_at.as_deref()),
            o.summary,
        )
    }

    fn run(&self, out: &mut String, run: &RunGroup) {
        let title = run
            .title
            .as_deref()
            .map(|t| format!(" - {t}"))
            .unwrap_or_default();
        out.push_str(&format!("\n### {}{title}\n\n", run.slug));
        out.push_str(&format!(
            "`{}` · {} · branch {} · PR {} · orchestrator sessions {}\n\n",
            run.project,
            run.status,
            dash(run.branch.as_deref()),
            dash(run.pr_url.as_deref()),
            joined(&run.orchestrator_session_ids),
        ));
        list(out, run.tasks.iter().map(|e| self.fleet_line(e)).collect());
    }

    pub fn markdown(&self) -> String {
        let mut out = format!("# Journal {} ({})\n", self.date, self.offset);
        if let Some(project) = &self.project {
            out.push_str(&format!("\nProject: {project}\n"));
        }
        out.push_str("\n## In Flight\n\n");
        let fleet = self
            .runs
            .iter()
            .flat_map(|r| &r.tasks)
            .chain(&self.standalone);
        let mut live: Vec<String> = fleet
            .filter(|e| e.in_flight)
            .map(|e| self.fleet_live(e))
            .collect();
        live.extend(
            self.operator
                .iter()
                .filter(|o| o.in_flight)
                .map(|o| self.operator_live(o)),
        );
        list(&mut out, live);
        out.push_str("\n## Fleet Runs\n");
        if self.runs.is_empty() && self.standalone.is_empty() {
            out.push('\n');
            list(&mut out, Vec::new());
        }
        for run in &self.runs {
            self.run(&mut out, run);
        }
        if !self.standalone.is_empty() {
            out.push_str("\n### Standalone fleet sessions\n\n");
            list(
                &mut out,
                self.standalone.iter().map(|e| self.fleet_line(e)).collect(),
            );
        }
        out.push_str("\n## Operator Sessions\n\n");
        list(
            &mut out,
            self.operator
                .iter()
                .map(|o| self.operator_line(o))
                .collect(),
        );
        out
    }
}
