use super::answers::Answers;
use super::schema::{Phase, QuestionType, Workflow};
use super::text;

pub const QUESTION: &str = "slug";
const PLACEHOLDER: &str = "{slug}";

pub(crate) fn is_slug(value: &str) -> bool {
    !value.is_empty() && text::slug(value) == value
}

pub(crate) fn in_text(text: &str, slug: &str) -> String {
    text.replace(PLACEHOLDER, slug)
}

pub(crate) fn in_workflow(workflow: &Workflow, answers: &Answers) -> Workflow {
    let mut workflow = workflow.clone();
    if let Some(slug) = answers.get(QUESTION) {
        let commands = workflow.checks.values_mut();
        commands
            .chain(workflow.phases.iter_mut().flat_map(texts))
            .for_each(|text| *text = in_text(text, slug));
    }
    workflow
}

fn texts(phase: &mut Phase) -> impl Iterator<Item = &mut String> {
    let maps = phase.fan_out.iter_mut().map(|f| &mut f.map);
    let asks = phase.gate.iter_mut().map(|g| &mut g.ask);
    phase
        .artifact
        .iter_mut()
        .chain(&mut phase.inputs)
        .chain(maps)
        .chain(asks)
        .chain([&mut phase.title, &mut phase.goal])
        .chain([&mut phase.rule, &mut phase.done_when])
}

pub(crate) fn lacks_its_question(workflow: &Workflow) -> bool {
    let example = [(QUESTION.to_string(), "x".to_string())].into();
    let is_asked = workflow
        .questions
        .iter()
        .any(|q| q.id == QUESTION && q.kind == QuestionType::Text && q.required);
    !is_asked && in_workflow(workflow, &example) != *workflow
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::testkit::example;

    #[test]
    fn a_slug_in_the_title_of_a_phase_is_filled_and_needs_its_question() {
        let mut workflow = example();
        workflow.questions.retain(|q| q.id != QUESTION);
        assert!(!lacks_its_question(&workflow));
        workflow.phases[0].title = "Plan {slug}".into();

        assert!(lacks_its_question(&workflow));
        let answers = [(QUESTION.to_string(), "blue-door".to_string())].into();
        let filled = in_workflow(&workflow, &answers);
        assert_eq!(filled.phases[0].title, "Plan blue-door");
    }
}
