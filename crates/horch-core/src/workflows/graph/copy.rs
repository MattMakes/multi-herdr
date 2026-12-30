use std::collections::BTreeSet;
use std::sync::OnceLock;

use super::compile::{choice_of, choices_to_make, quoted, Compiler};
use super::{Edge, Graph, Node, Problem};
use crate::roster::hooks::HookMap;
use crate::workflows::catalog::{LoadError, WorkflowCatalog};
use crate::workflows::flow::Flow;
use crate::workflows::schema::{
    Edits, FinalSteps, Phase, Question, Workflow, FORMAT_VERSION, PRIVATE_QUESTION,
};
use crate::workflows::slug::QUESTION as FOLDER_QUESTION;
use crate::workflows::text::{dedup, named_phases, names_path};
use crate::workflows::validate::{problems_of_a_copy, used_questions, Surroundings};

mod waits;

pub const NOT_PROVEN: &str = "not proven by a live test";

#[cfg(test)]
mod tests;

fn built_in() -> &'static WorkflowCatalog {
    static BUILT_IN: OnceLock<WorkflowCatalog> = OnceLock::new();
    BUILT_IN.get_or_init(WorkflowCatalog::bundled)
}

impl Graph {
    pub fn copy_of(workflow: &Workflow, revision: String, name: &str) -> Graph {
        let links_into = |phase: &Phase| {
            let link = |earlier: &String| Edge {
                from: earlier.clone(),
                to: phase.id.clone(),
            };
            phase.after.iter().map(link).collect::<Vec<_>>()
        };
        Graph {
            version: FORMAT_VERSION,
            id: super::id_of(name),
            name: name.to_string(),
            description: workflow.intent.clone(),
            fork_of: Some(workflow.id.clone()),
            fork_revision: Some(revision),
            nodes: workflow.phases.iter().map(node_of).collect(),
            edges: workflow.phases.iter().flat_map(links_into).collect(),
        }
    }

    pub fn original(&self) -> Option<Workflow> {
        built_in().load(self.fork_of.as_ref()?).ok()
    }

    pub(super) fn problems_of_a_copy(
        &self,
        original_id: &str,
        around: &Surroundings,
    ) -> Vec<Problem> {
        let loaded = built_in().load(original_id);
        let (original, steps) = match (loaded, built_in().final_steps()) {
            (Ok(original), Ok(steps)) => (original, steps),
            (Err(error), _) | (_, Err(error)) => return vec![no_original(original_id, &error)],
        };
        let found: Vec<Problem> = self
            .nodes
            .iter()
            .flat_map(|node| open_points(node, &original))
            .collect();
        if !found.is_empty() || self.require_form().is_err() {
            return found;
        }
        self.problems_of_the_whole(&original, &steps, around)
    }

    fn problems_of_the_whole(
        &self,
        original: &Workflow,
        steps: &FinalSteps,
        around: &Surroundings,
    ) -> Vec<Problem> {
        let compiler = Compiler::of(self, Some(original), around);
        let workflow = self.workflow_of_a_copy(original, around);
        let left_out = self.left_out(original);
        let mut found = Vec::new();
        for problem in problems_of_a_copy(&workflow, &left_out, steps, around) {
            let node = problem.at.strip_prefix("phase ");
            let problem = match node {
                Some(number) => Problem {
                    node: compiler.node_with(number),
                    text: problem.text,
                },
                None if problem.at.is_empty() => Problem::of_graph(problem.text),
                None => Problem::of_graph(format!("final {}: {}", problem.at, problem.text)),
            };
            if !found.contains(&problem) {
                found.push(problem);
            }
        }
        found
    }

    pub(super) fn workflow_of_a_copy(
        &self,
        original: &Workflow,
        around: &Surroundings,
    ) -> Workflow {
        let compiler = Compiler::of(self, Some(original), around);
        let order = self.order().unwrap_or_default();
        let phases: Vec<Phase> = order
            .iter()
            .flat_map(|node| match &node.phase {
                None => compiler.new_phases(node),
                Some(id) => {
                    let phase = original.phases.iter().find(|p| p.id == *id);
                    let edited = phase.map(|p| self.edited(p, node, original, &compiler));
                    edited.into_iter().collect()
                }
            })
            .collect();
        let mut triggers = original.triggers.clone();
        triggers.push(self.name.clone());
        let mut workflow = Workflow {
            id: self.id.clone(),
            title: self.name.clone(),
            intent: self.description.clone(),
            triggers,
            deliverables: dedup(phases.iter().flat_map(Phase::outputs).collect()),
            phases,
            ..original.clone()
        };
        workflow.questions = self.questions(&workflow, original);
        workflow
    }

    fn edited(
        &self,
        phase: &Phase,
        node: &Node,
        original: &Workflow,
        compiler: &Compiler,
    ) -> Phase {
        let sources = self.links_into(&node.id);
        let number = |id: &&str| compiler.last_number(id);
        let mut inputs = self.kept_inputs(phase, original);
        for source in self
            .nodes
            .iter()
            .filter(|n| sources.contains(&n.id.as_str()))
        {
            let is_new_link = !compiler
                .last_number(&source.id)
                .is_some_and(|id| phase.after.contains(&id));
            if is_new_link {
                inputs.extend(compiler.outputs(source));
            }
        }
        Phase {
            teammate: compiler.teammates_of_a_step(node),
            skills: node.all_skills(),
            after: sources.iter().filter_map(number).collect(),
            inputs: dedup(inputs),
            rule: rule_of(phase, node),
            runs_on: choice_of(&node.runs_on, &node.fallback),
            node: Some(node.id.clone()),
            ..phase.clone()
        }
    }

    fn kept_inputs(&self, phase: &Phase, original: &Workflow) -> Vec<String> {
        let kept: BTreeSet<&str> = self
            .nodes
            .iter()
            .filter_map(|n| n.phase.as_deref())
            .collect();
        Flow::of(&original.phases)
            .map(|flow| flow.inputs(phase, &kept))
            .unwrap_or_else(|_| phase.inputs.clone())
    }

    fn questions(&self, workflow: &Workflow, original: &Workflow) -> Vec<Question> {
        let used = used_questions(workflow);
        let informs_a_phase = |question: &Question| {
            let mut informed = question.informs.iter();
            informed.any(|id| workflow.phases.iter().any(|p| p.id == *id))
        };
        let is_needed = |question: &&Question| {
            [FOLDER_QUESTION, PRIVATE_QUESTION].contains(&question.id.as_str())
                || used.contains(&question.id)
                || informs_a_phase(question)
        };
        let mut questions: Vec<Question> = original
            .questions
            .iter()
            .filter(is_needed)
            .cloned()
            .collect();
        let has_new_node = self.nodes.iter().any(|node| node.phase.is_none());
        if has_new_node && !questions.iter().any(|q| q.id == FOLDER_QUESTION) {
            let new = workflow
                .phases
                .iter()
                .filter(|p| !original.phases.iter().any(|o| o.id == p.id));
            questions.push(Question {
                informs: new.map(|p| p.id.clone()).collect(),
                ..self.folder_question()
            });
        }
        questions
    }

    fn left_out(&self, original: &Workflow) -> Vec<Phase> {
        let is_kept = |id: &String| self.nodes.iter().any(|n| n.phase.as_ref() == Some(id));
        let phases = original.phases.iter();
        phases.filter(|p| !is_kept(&p.id)).cloned().collect()
    }

    pub(super) fn has_the_skills_of_its_phase(&self, node: &Node, original: &Workflow) -> bool {
        let mut phases = original.phases.iter();
        phases.any(|p| node.phase.as_ref() == Some(&p.id) && node.all_skills() == p.skills)
    }

    pub(super) fn hints_of_a_copy(
        &self,
        original: &Workflow,
        around: &Surroundings,
    ) -> Vec<Problem> {
        let workflow = self.workflow_of_a_copy(original, around);
        let mut found = Vec::new();
        if built_in().revision(&original.id).ok() != self.fork_revision {
            let id = &original.id;
            found.push(Problem::of_graph(format!(
                "{id} has changed since this copy. The copy uses the present text of its phases"
            )));
        }
        if original.not_fired {
            let text = format!("its original {}", not_proven(&original.id));
            found.push(Problem::of_graph(text));
        }
        let absent = self.left_out(original);
        let lost = waits::lost_waits(original, &workflow);
        found.extend(lost.into_iter().map(Problem::of_graph));
        let hint_of = |phase| Problem::of_graph(what_falls_away(phase, &workflow));
        found.extend(absent.iter().map(hint_of));
        let is_asked = |id: &String| workflow.questions.iter().any(|q| q.id == *id);
        let lost = original.questions.iter().filter(|q| !is_asked(&q.id));
        found.extend(lost.map(|question| {
            let (id, ask) = (&question.id, &question.ask);
            Problem::of_graph(format!(
                "the question '{id}' falls away, because no phase of this copy uses it: {ask}"
            ))
        }));
        found.extend(self.nodes_that_no_review_reads(&workflow, around, original));
        found
    }

    fn nodes_that_no_review_reads(
        &self,
        workflow: &Workflow,
        around: &Surroundings,
        original: &Workflow,
    ) -> Vec<Problem> {
        let review = workflow.final_review.as_ref();
        let review = review.filter(|id| workflow.phases.iter().any(|p| p.id == **id));
        let (Some(review), Ok(flow)) = (review, Flow::of(&workflow.phases)) else {
            return Vec::new();
        };
        let compiler = Compiler::of(self, Some(original), around);
        let is_unread = |node: &&Node| {
            let number = compiler.last_number(&node.id);
            node.phase.is_none() && number.is_some_and(|id| !flow.is_before(&id, review))
        };
        let unread = self.nodes.iter().filter(is_unread);
        let text = format!(
            "the final review {review} does not wait for it, so nothing reviews its work: link it to a phase before the final review"
        );
        unread
            .map(|node| Problem::of_node(&node.id, text.clone()))
            .collect()
    }
}

pub fn not_proven(id: &str) -> String {
    format!("{id} is {NOT_PROVEN}")
}

fn node_of(phase: &Phase) -> Node {
    Node {
        id: phase.id.clone(),
        phase: Some(phase.id.clone()),
        skill: phase.skills.first().cloned().unwrap_or_default(),
        skills: match phase.skills.len() {
            1 => Vec::new(),
            _ => phase.skills.clone(),
        },
        teammate: phase.teammate.primary.clone(),
        ..Node::default()
    }
}

fn no_original(id: &str, error: &LoadError) -> Problem {
    let id = id.escape_debug();
    Problem::of_graph(match error {
        LoadError::NotAWorkflow { .. } => format!(
            "it is a copy of '{id}', which this horch does not have: update horch, or make a copy of another workflow"
        ),
        LoadError::Unreadable { .. } => format!("it is a copy of '{id}', and {error}"),
    })
}

fn open_points(node: &Node, original: &Workflow) -> Vec<Problem> {
    let mut texts = choices_to_make(node);
    let is_known = |id: &&String| original.phases.iter().any(|p| p.id == **id);
    if let Some(id) = node.phase.as_ref().filter(|id| !is_known(id)) {
        let (id, original) = (id.escape_debug(), &original.id);
        texts.push(format!(
            "it is the phase '{id}' of {original}, which this horch does not have: delete the step, or make a new copy of {original}"
        ));
    }
    let has_a_choice = !choice_of(&node.runs_on, &node.fallback).is_default();
    let mut phases = original.phases.iter();
    let is_a_map = phases.any(|p| node.phase.as_ref() == Some(&p.id) && p.edits == Edits::Map);
    if is_a_map && has_a_choice {
        texts.push("a map of tickets comes in the place of this phase, so its choice of a harness, model or effort has no effect: remove runs_on".into());
    }
    let of_node = |text| Problem::of_node(&node.id, text);
    texts.into_iter().map(of_node).collect()
}

fn rule_of(phase: &Phase, node: &Node) -> String {
    let rule = phase.rule.trim_end();
    match quoted(&node.instructions, "   > ") {
        Some(quote) => format!(
            "{rule}\n\n   Follow also these instructions of the operator for the step:\n\n{quote}"
        ),
        None => phase.rule.clone(),
    }
}

fn what_falls_away(phase: &Phase, copy: &Workflow) -> String {
    let id = &phase.id;
    let mut parts = vec![format!(
        "the phase {id} ({}) is not in this copy",
        phase.title
    )];
    let others = |is_one: &dyn Fn(&Phase) -> bool| {
        let ids = copy.phases.iter().filter(|p| is_one(p));
        ids.map(|p| p.id.as_str()).collect::<Vec<_>>().join(", ")
    };
    if let Some(gate) = &phase.gate {
        parts.push(format!("Nobody asks you its question: {}", gate.ask));
    }
    if copy.final_review.as_ref() == Some(id) {
        parts.push("It is the final review, so no phase judges the complete work".into());
    }
    let hooks = names_of(&phase.hooks);
    if !hooks.is_empty() {
        parts.push(format!("Its hooks do not run: {hooks}"));
    }
    let outputs = phase.outputs();
    let names_it = |text: &str| {
        named_phases(text).contains(id) || outputs.iter().any(|path| names_path(text, path))
    };
    let readers = others(&|p| names_it(&p.rule) || names_it(&p.goal) || names_it(&p.done_when));
    if !readers.is_empty() {
        parts.push(format!(
            "The text of these phases still names it: {readers}"
        ));
    }
    let askers = others(&|p| p.gate.as_ref().is_some_and(|gate| names_it(&gate.ask)));
    if !askers.is_empty() {
        parts.push(format!(
            "The question of these phases still names it: {askers}"
        ));
    }
    let always_runs = |id: &String| {
        let mut phases = copy.phases.iter();
        phases.any(|p| p.id == *id && p.when.is_none())
    };
    let can_have_no_fix = |p: &Phase| {
        let fix = p.review_loop.as_ref().map(|l| &l.fix);
        fix.is_some_and(|fix| fix.contains(id) && !fix.iter().any(always_runs))
    };
    let reviews = others(&can_have_no_fix);
    if !reviews.is_empty() {
        parts.push(format!(
            "When no other phase repairs the findings of these phases, the orchestrator asks you: {reviews}"
        ));
    }
    parts.join(". ")
}

fn names_of(hooks: &HookMap) -> String {
    let entries = hooks.values().flatten();
    entries
        .map(|entry| entry.id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}
