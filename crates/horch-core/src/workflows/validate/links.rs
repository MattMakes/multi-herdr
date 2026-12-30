use std::collections::BTreeSet;

use super::{Problem, Subject};
use crate::workflows::flow::Flow;
use crate::workflows::schema::{Phase, Question, QuestionType, Web, Workflow};
use crate::workflows::when::Condition;

pub(super) fn problems(subject: &Subject) -> (Vec<Problem>, bool) {
    let workflow = subject.workflow;
    let mut structure = after_ids(subject);
    structure.extend(repeated_ids(subject));
    if structure.is_empty() {
        structure.extend(Flow::of(&workflow.phases).err().map(|cycle| {
            let spot = subject.phase_spot(cycle.0.first().map_or("", String::as_str));
            spot.problem("V5", "after", cycle.to_string())
        }));
    }
    structure.extend(conditions(subject));
    structure.extend(questions(subject));
    let is_sound = structure.is_empty();
    structure.extend(other_ids(subject));
    (structure, is_sound)
}

fn is_phase(workflow: &Workflow, id: &str) -> bool {
    workflow.phases.iter().any(|p| p.id == id)
}

fn unknown_phase(id: &str) -> String {
    format!("'{id}' is not a phase of the workflow")
}

fn after_ids(subject: &Subject) -> Vec<Problem> {
    let workflow = subject.workflow;
    let unknown = |phase: &Phase| {
        let spot = subject.phase_spot(&phase.id);
        phase
            .after
            .iter()
            .filter(|id| !is_phase(workflow, id))
            .map(|id| spot.problem("V4", "after", unknown_phase(id)))
            .collect::<Vec<_>>()
    };
    workflow.phases.iter().flat_map(unknown).collect()
}

fn other_ids(subject: &Subject) -> Vec<Problem> {
    let workflow = subject.workflow;
    let spot = subject.spot();
    let is_unknown = |id: &String| !is_phase(workflow, id) && !subject.is_left_out(id);
    let informs = workflow.questions.iter().flat_map(|q| {
        let key = format!("questions.{}.informs", q.id);
        q.informs.iter().map(move |id| (key.clone(), id))
    });
    let of_workflow = informs
        .chain(
            workflow
                .final_review
                .iter()
                .map(|id| ("final_review".to_string(), id)),
        )
        .filter(|(_, id)| is_unknown(id))
        .map(|(key, id)| spot.problem("V4", key, unknown_phase(id)));
    let fixes = workflow.phases.iter().flat_map(|phase| {
        let spot = subject.phase_spot(&phase.id);
        phase
            .review_loop
            .iter()
            .flat_map(|l| &l.fix)
            .filter(|id| is_unknown(id))
            .map(|id| spot.problem("V4", "loop.fix", unknown_phase(id)))
            .collect::<Vec<_>>()
    });
    of_workflow.chain(fixes).collect()
}

fn repeated_ids(subject: &Subject) -> Vec<Problem> {
    let mut seen = BTreeSet::new();
    subject
        .workflow
        .phases
        .iter()
        .filter(|phase| !seen.insert(phase.id.as_str()))
        .map(|phase| {
            let text = format!("the id '{}' is there 2 times", phase.id);
            subject.phase_spot(&phase.id).problem("V6", "id", text)
        })
        .collect()
}

fn conditions(subject: &Subject) -> Vec<Problem> {
    let workflow = subject.workflow;
    let spot = subject.spot();
    let mut found = Vec::new();
    for phase in &workflow.phases {
        for text in phase.when.iter().flat_map(|w| condition(workflow, w)) {
            found.push(subject.phase_spot(&phase.id).problem("V17", "when", text));
        }
    }
    for step in &workflow.final_steps {
        for text in step.when.iter().flat_map(|w| condition(workflow, w)) {
            let key = format!("final.{}.when", step.step);
            found.push(spot.problem("V17", key, text));
        }
    }
    if let Web::When(web) = &workflow.web {
        for text in condition(workflow, &web.when) {
            found.push(spot.problem("V17", "web.when", text));
        }
    }
    found
}

fn condition(workflow: &Workflow, text: &str) -> Vec<String> {
    let parsed = match Condition::parse(text) {
        Ok(parsed) => parsed,
        Err(error) => return vec![error.to_string()],
    };
    parsed
        .comparisons()
        .filter_map(|(key, value)| {
            let Some(question) = workflow.questions.iter().find(|q| q.id == key) else {
                return Some(format!("'{key}' is not a question"));
            };
            let choices = question.choices();
            if choices.contains(&value) {
                None
            } else if choices.is_empty() {
                Some(format!(
                    "the question '{key}' has no options, so a condition cannot use it"
                ))
            } else {
                Some(format!(
                    "'{value}' is not an option of '{key}': {}",
                    choices.join(", ")
                ))
            }
        })
        .collect()
}

pub(in crate::workflows) fn used_questions(workflow: &Workflow) -> BTreeSet<String> {
    let web = match &workflow.web {
        Web::When(web) => Some(&web.when),
        Web::Always(_) => None,
    };
    let phases = workflow.phases.iter().filter_map(|p| p.when.as_ref());
    let steps = workflow.final_steps.iter().filter_map(|s| s.when.as_ref());
    phases
        .chain(steps)
        .chain(web)
        .filter_map(|text| Condition::parse(text).ok())
        .flat_map(|c| c.keys().into_iter().map(str::to_string).collect::<Vec<_>>())
        .collect()
}

fn questions(subject: &Subject) -> Vec<Problem> {
    let workflow = subject.workflow;
    let used = used_questions(workflow);
    let spot = subject.spot();
    let mut found = Vec::new();
    for (at, question) in workflow.questions.iter().enumerate() {
        let key = format!("questions.{}", question.id);
        let is_repeated = workflow.questions[..at].iter().any(|q| q.id == question.id);
        let is_used = used.contains(&question.id);
        let texts = question_texts(question, is_repeated, is_used);
        found.extend(texts.into_iter().map(|t| spot.problem("V17", &key, t)));
    }
    found
}

fn question_texts(question: &Question, is_repeated: bool, is_used: bool) -> Vec<&'static str> {
    let is_word = !question.id.is_empty()
        && question
            .id
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
    let has_default = question.default.is_some();
    let is_wrong_default = question
        .default
        .as_ref()
        .is_some_and(|d| crate::workflows::answers::accepts(question, &d.0).is_err());
    let is_choice = question.kind == QuestionType::Choice;
    let distinct: BTreeSet<&String> = question.options.iter().collect();
    [
        (!is_word, "the id is not letters, digits, _ or -"),
        (is_repeated, "the id is there 2 times"),
        (question.ask.trim().is_empty(), "the question has no text"),
        (
            has_default == question.required,
            "a question has 1 of default and required: true",
        ),
        (
            is_used && !has_default,
            "a condition uses the question, so it needs a default",
        ),
        (is_wrong_default, "the default is not an answer to it"),
        (
            is_choice && (question.options.len() < 2 || distinct.len() < question.options.len()),
            "a choice needs 2 or more different options",
        ),
        (
            !is_choice && !question.options.is_empty(),
            "only a choice has options",
        ),
        (
            !is_used && question.informs.is_empty(),
            "no when and no informs uses the question",
        ),
    ]
    .into_iter()
    .filter_map(|(is_wrong, text)| is_wrong.then_some(text))
    .collect()
}
