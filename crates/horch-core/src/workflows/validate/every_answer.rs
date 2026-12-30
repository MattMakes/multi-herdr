use std::collections::BTreeSet;

use super::links::used_questions;
use super::{Problem, Subject};
use crate::workflows::answers::{combinations, line, Answers};
use crate::workflows::checks::VERDICT;
use crate::workflows::flow::{holds, overlaps, writes, Flow};
use crate::workflows::schema::{Phase, ReviewLoop};
use crate::workflows::text::{dedup, named_phases, names_path};

const MAX_COMBINATIONS: usize = 1024;
const ROUNDS: std::ops::RangeInclusive<u8> = 1..=5;
const IF_IT_RAN: &str = "if it ran";

struct View<'a> {
    subject: &'a Subject<'a>,
    flow: Flow<'a>,
}

pub(super) fn problems(subject: &Subject) -> Vec<Problem> {
    let workflow = subject.workflow;
    let Ok(flow) = Flow::of(&workflow.phases) else {
        return Vec::new();
    };
    let view = View { subject, flow };
    let mut found = view.fixed_problems();
    let used = used_questions(workflow);
    match combinations(&workflow.questions, &used, MAX_COMBINATIONS) {
        Some(all) => found.extend(view.problems_of(&all)),
        None => {
            let text = format!("the conditions give more than {MAX_COMBINATIONS} combinations");
            found.push(subject.spot().problem("V17", "questions", text));
        }
    }
    found
}

impl<'a> View<'a> {
    fn phases(&self) -> impl Iterator<Item = &'a Phase> {
        self.subject.workflow.phases.iter()
    }

    fn problem(&self, phase: &Phase, rule: &str, key: &str, text: String) -> Problem {
        self.subject.phase_spot(&phase.id).problem(rule, key, text)
    }

    fn fixed_problems(&self) -> Vec<Problem> {
        let mut found = self.deliverables();
        for phase in self.phases() {
            found.extend(self.inputs(phase));
            found.extend(self.gate(phase));
            found.extend(self.review_loop(phase));
        }
        found.extend(self.final_review());
        found
    }

    fn problems_of(&self, all: &[Answers]) -> Vec<Problem> {
        let mut seen = BTreeSet::new();
        let mut found = Vec::new();
        for answers in all {
            let example = line(answers).map_or(String::new(), |line| format!(" ({line})"));
            for problem in self.with_answers(answers) {
                if seen.insert(problem.clone()) {
                    let text = format!("{}{example}", problem.text);
                    found.push(Problem { text, ..problem });
                }
            }
        }
        found
    }

    fn with_answers(&self, answers: &Answers) -> Vec<Problem> {
        let active: BTreeSet<&str> = self
            .phases()
            .filter(|p| holds(p.when.as_deref(), answers).unwrap_or(false))
            .map(|p| p.id.as_str())
            .collect();
        if active.is_empty() {
            let text = "these answers leave no phase";
            return vec![self.subject.spot().problem("V17", "phases", text)];
        }
        let mut found = Vec::new();
        for phase in self.phases().filter(|p| active.contains(p.id.as_str())) {
            found.extend(self.unread_outputs(phase, &active));
            found.extend(self.gate_of_absent_work(phase, &active));
            found.extend(self.loop_without_fix(phase, &active));
        }
        found.extend(self.absent_final_review(&active));
        found
    }

    fn deliverables(&self) -> Vec<Problem> {
        let spot = self.subject.spot();
        let steps: Vec<&Phase> = self.subject.tickets().map(|(_, t)| &t.phase).collect();
        self.subject
            .workflow
            .deliverables
            .iter()
            .filter(|path| {
                !self
                    .phases()
                    .chain(steps.iter().copied())
                    .any(|p| writes(p, path))
            })
            .map(|path| spot.problem("V9", "deliverables", format!("no phase writes '{path}'")))
            .collect()
    }

    fn inputs(&self, phase: &Phase) -> Vec<Problem> {
        let is_written_by_a_phase = !phase.work.is_done_by_the_orchestrator();
        let map = phase.fan_out.iter().filter(|_| is_written_by_a_phase);
        let map = map.map(|f| ("fan_out.map", &f.map));
        phase
            .inputs
            .iter()
            .map(|input| ("inputs", input))
            .chain(map)
            .filter(|(_, path)| self.flow.writers_before(path, &phase.id).is_empty())
            .map(|(key, path)| self.problem(phase, "V10", key, self.no_writer_before(path)))
            .collect()
    }

    fn no_writer_before(&self, path: &str) -> String {
        let has_writer = self.phases().any(|p| writes(p, path));
        match self.subject.writer_left_out(path) {
            Some(writer) if !has_writer => format!(
                "the phase {} writes '{path}', and it is not in this copy: put that phase back, or delete this one too",
                writer.id
            ),
            _ => format!(
                "no phase before it writes '{path}': link the phase that writes it to this one"
            ),
        }
    }

    fn named_outputs(&self, question: &str) -> Vec<String> {
        let paths = self.phases().flat_map(|p| p.artifact.clone()).collect();
        dedup(paths)
            .into_iter()
            .filter(|path| names_path(question, path))
            .collect()
    }

    fn gate(&self, phase: &Phase) -> Vec<Problem> {
        let Some(gate) = &phase.gate else {
            return Vec::new();
        };
        let late_paths = self
            .named_outputs(&gate.ask)
            .into_iter()
            .filter(|path| self.flow.writers_before(path, &phase.id).is_empty())
            .filter(|path| self.subject.writer_left_out(path).is_none())
            .map(|path| format!("the gate names {path}, which no phase before it writes"));
        let late_phases = named_phases(&gate.ask)
            .into_iter()
            .filter(|id| !self.flow.is_before(id, &phase.id) && !self.subject.is_left_out(id))
            .map(|id| format!("the gate names phase {id}, which it does not wait for"));
        let mut found: Vec<Problem> = late_paths
            .chain(late_phases)
            .map(|text| self.problem(phase, "V8", "gate.ask", text))
            .collect();
        let has_waiting_task = self.phases().any(|p| p.after.contains(&phase.id))
            || self.subject.tickets().next().is_some();
        if gate.default.is_some() && has_waiting_task {
            let text = "a task waits for this phase, so its gate has no default answer";
            found.push(self.problem(phase, "V15", "gate.default", text.into()));
        }
        found
    }

    fn gate_of_absent_work(&self, phase: &Phase, active: &BTreeSet<&str>) -> Vec<Problem> {
        let Some(gate) = &phase.gate else {
            return Vec::new();
        };
        if gate.ask.to_lowercase().contains(IF_IT_RAN) {
            return Vec::new();
        }
        let is_off = |p: &&Phase| !active.contains(p.id.as_str());
        let paths = self
            .named_outputs(&gate.ask)
            .into_iter()
            .filter(|path| {
                let writers = self.flow.writers_before(path, &phase.id);
                !writers.is_empty() && writers.iter().all(is_off)
            })
            .map(|path| format!("the gate names {path}, and the phase that writes it can be off"));
        let phases = named_phases(&gate.ask)
            .into_iter()
            .filter(|id| self.flow.is_before(id, &phase.id) && !active.contains(id.as_str()))
            .map(|id| format!("the gate names phase {id}, which can be off"));
        paths
            .chain(phases)
            .map(|text| format!("{text}; add the words '{IF_IT_RAN}'"))
            .map(|text| self.problem(phase, "V8", "gate.ask", text))
            .collect()
    }

    fn unread_outputs(&self, phase: &Phase, active: &BTreeSet<&str>) -> Vec<Problem> {
        let deliverables = &self.subject.workflow.deliverables;
        let read: Vec<String> = self
            .phases()
            .filter(|p| active.contains(p.id.as_str()) && self.flow.is_before(&phase.id, &p.id))
            .flat_map(|p| self.flow.inputs(p, active))
            .chain(deliverables.iter().cloned())
            .collect();
        phase
            .outputs()
            .into_iter()
            .filter(|output| !read.iter().any(|path| overlaps(output, path)))
            .map(|output| {
                let text = format!("no later phase reads '{output}', and deliverables has not it");
                self.problem(phase, "V9", "artifact", text)
            })
            .collect()
    }

    fn review_loop(&self, phase: &Phase) -> Vec<Problem> {
        let Some(ReviewLoop { fix, max_rounds }) = &phase.review_loop else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut add = |key, text: String| found.push(self.problem(phase, "V16", key, text));
        if !max_rounds.is_some_and(|n| ROUNDS.contains(&n)) {
            let (first, last) = (ROUNDS.start(), ROUNDS.end());
            add(
                "loop.max_rounds",
                format!("a loop needs a limit from {first} to {last}"),
            );
        }
        if fix.is_empty() {
            add("loop.fix", "a loop names 1 or more phases to fix".into());
        }
        for id in fix {
            let is_known = self.phases().any(|p| p.id == *id);
            if is_known && !self.flow.is_before(id, &phase.id) {
                add("loop.fix", format!("phase {id} is not before this phase"));
            }
        }
        if !has_verdict(phase) {
            add("checks", "a loop needs the check 'verdict'".into());
        }
        found
    }

    fn loop_without_fix(&self, phase: &Phase, active: &BTreeSet<&str>) -> Option<Problem> {
        let fix = &phase.review_loop.as_ref()?.fix;
        let is_told_as_a_hint = fix.iter().any(|id| self.subject.is_left_out(id));
        let is_lost = !fix.is_empty() && !fix.iter().any(|id| active.contains(id.as_str()));
        (is_lost && !is_told_as_a_hint).then(|| {
            let text = "these answers leave no phase of loop.fix".to_string();
            self.problem(phase, "V16", "loop.fix", text)
        })
    }

    fn judge(&self) -> Option<&'a Phase> {
        let id = self.subject.workflow.final_review.as_ref()?;
        self.phases().find(|p| p.id == *id)
    }

    fn final_review(&self) -> Vec<Problem> {
        if self.subject.workflow.final_review.is_none() {
            let text = "name the phase that judges the whole product";
            return vec![self.subject.spot().problem("V13", "final_review", text)];
        }
        let Some(judge) = self.judge() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        if !has_verdict(judge) {
            let text = "the final review needs the check 'verdict'".to_string();
            found.push(self.problem(judge, "V13", "checks", text));
        }
        let ungated = self.phases().filter(|p| {
            p.changes_the_product() && p.gate.is_none() && self.flow.is_before(&judge.id, &p.id)
        });
        found.extend(ungated.map(|p| {
            let text = format!(
                "it changes the product after the final review {}, so it needs a gate",
                judge.id
            );
            self.problem(p, "V13", "gate", text)
        }));
        found
    }

    fn absent_final_review(&self, active: &BTreeSet<&str>) -> Vec<Problem> {
        let Some(judge) = self.judge() else {
            return Vec::new();
        };
        let is_active = |p: &&Phase| active.contains(p.id.as_str());
        if !is_active(&judge) {
            let edit = self
                .phases()
                .filter(is_active)
                .find(|p| p.changes_the_product());
            return edit
                .map(|p| {
                    let text = format!(
                        "these answers switch the final review off, and phase {} changes the product",
                        p.id
                    );
                    self.problem(judge, "V13", "when", text)
                })
                .into_iter()
                .collect();
        }
        self.phases()
            .filter(is_active)
            .filter(|p| p.review_loop.is_some() && p.id != judge.id)
            .filter(|p| {
                !self.flow.is_before(&p.id, &judge.id) && !self.flow.is_before(&judge.id, &p.id)
            })
            .map(|p| {
                let text = format!(
                    "its fix can change work while the final review {} reads it; put it before the final review",
                    judge.id
                );
                self.problem(p, "V13", "loop", text)
            })
            .collect()
    }
}

fn has_verdict(phase: &Phase) -> bool {
    phase.checks.iter().any(|check| check == VERDICT)
}
