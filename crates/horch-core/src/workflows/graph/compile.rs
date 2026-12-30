use std::collections::BTreeMap;

use super::{Graph, Node, Problem};
use crate::roster::Teammate;
use crate::skill_graph::Category;
use crate::taskledger::map::{skill_category, GENERIC_LADDER};
use crate::workflows::checks::REPO;
use crate::workflows::plan::highest_id;
use crate::workflows::schema::{
    Edits, Fire, Phase, Question, QuestionType, Scalar, Teammates, Web, Workflow, FORMAT_VERSION,
    REPO_CHECK,
};
use crate::workflows::slug::QUESTION;
use crate::workflows::text::{dedup, slug, ticked};
use crate::workflows::validate::{phase_texts, task, Surroundings};

const RULE: &str = "Read each report that step 1 names before you start. Do only the work of this step, because each later step has its own ticket. When the work changes files of the project, commit them. Your report says what you did, what you decided and what a later step needs to know.";

impl Graph {
    pub fn problems(&self, around: &Surroundings) -> Vec<Problem> {
        let mut found = Vec::new();
        if self.description.trim().is_empty() {
            let text = "it has no description: say in 1 or 2 sentences when to use it";
            found.push(Problem::of_graph(text));
        }
        match &self.fork_of {
            Some(original) => found.extend(self.problems_of_a_copy(original, around)),
            None => found.extend(self.problems_of_nodes(around)),
        }
        found
    }

    fn problems_of_nodes(&self, around: &Surroundings) -> Vec<Problem> {
        let compiler = Compiler::of(self, None, around);
        let mut found = Vec::new();
        for node in &self.nodes {
            let mut texts = choices_to_make(node);
            if texts.is_empty() {
                texts = dedup(phase_texts(&compiler.new_phase(node), around));
            }
            found.extend(texts.into_iter().map(|t| Problem::of_node(&node.id, t)));
        }
        found
    }

    pub fn compile(&self, around: &Surroundings) -> Result<Workflow, Vec<Problem>> {
        self.require_form().map_err(|error| error.problems())?;
        let problems = self.problems(around);
        if !problems.is_empty() {
            return Err(problems);
        }
        Ok(match self.original() {
            Some(original) => self.workflow_of_a_copy(&original, around),
            None => self.new_workflow(around),
        })
    }

    fn new_workflow(&self, around: &Surroundings) -> Workflow {
        let compiler = Compiler::of(self, None, around);
        let order = self.order().unwrap_or_default();
        let phases: Vec<Phase> = order.iter().map(|node| compiler.new_phase(node)).collect();
        Workflow {
            version: FORMAT_VERSION,
            id: self.id.clone(),
            title: self.name.clone(),
            category: main_category(&phases),
            intent: self.description.clone(),
            triggers: vec![self.name.clone()],
            not_for: Vec::new(),
            toolchain: Vec::new(),
            web: Web::Always(false),
            not_fired: false,
            hooks: Default::default(),
            questions: vec![self.folder_question()],
            checks: BTreeMap::new(),
            final_review: None,
            deliverables: phases.iter().flat_map(|p| p.artifact.clone()).collect(),
            phases,
            final_steps: Vec::new(),
            fire: Fire {
                fixture: String::new(),
                request: String::new(),
                answers: BTreeMap::new(),
                demo: None,
            },
        }
    }

    pub(super) fn folder_question(&self) -> Question {
        Question {
            id: QUESTION.into(),
            ask: "Which folder of ai_docs/plans/ gets the reports of this run?".into(),
            kind: QuestionType::Text,
            options: Vec::new(),
            default: Some(Scalar(self.id.clone())),
            required: false,
            informs: Vec::new(),
        }
    }

    fn goal_of(&self, node: &Node) -> String {
        let skills = node.all_skills();
        let noun = if skills.len() == 1 { "skill" } else { "skills" };
        let goal = format!(
            "Use the {noun} {} for the request of the operator. This is 1 step of the workflow \"{}\".",
            ticked(&skills),
            self.name
        );
        match quoted(&node.instructions, "> ") {
            Some(quote) => {
                format!("{goal} Follow these instructions of the operator for the step:\n\n{quote}")
            }
            None => goal,
        }
    }
}

pub(super) struct Compiler<'a> {
    graph: &'a Graph,
    original: Option<&'a Workflow>,
    around: &'a Surroundings<'a>,
    numbers: BTreeMap<&'a str, String>,
}

impl<'a> Compiler<'a> {
    pub(super) fn of(
        graph: &'a Graph,
        original: Option<&'a Workflow>,
        around: &'a Surroundings<'a>,
    ) -> Compiler<'a> {
        let mut last = original.map_or(0, |workflow| highest_id(&workflow.phases));
        let mut number_of = |node: &Node| {
            node.phase.clone().unwrap_or_else(|| {
                last += 1;
                format!("{last:02}")
            })
        };
        let order = graph.order().unwrap_or_default();
        let numbers = order
            .into_iter()
            .map(|node| (node.id.as_str(), number_of(node)))
            .collect();
        Compiler {
            graph,
            original,
            around,
            numbers,
        }
    }

    pub(super) fn number(&self, node: &str) -> Option<String> {
        self.numbers.get(node).cloned()
    }

    pub(super) fn node_with(&self, number: &str) -> Option<String> {
        let mut numbers = self.numbers.iter();
        let (node, _) = numbers.find(|(_, found)| *found == number)?;
        Some(node.to_string())
    }

    pub(super) fn outputs(&self, node: &Node) -> Vec<String> {
        match (&node.phase, self.original) {
            (Some(phase), Some(original)) => {
                let mut phases = original.phases.iter();
                let found = phases.find(|p| p.id == *phase);
                found.map(Phase::outputs).unwrap_or_default()
            }
            _ => vec![report_of(node)],
        }
    }

    pub(super) fn teammates(&self, primary: &str, needed: &[&str]) -> Teammates {
        Teammates {
            primary: primary.to_string(),
            fallback: fallback_of(primary, needed, self.around),
        }
    }

    pub(super) fn new_phase(&self, node: &Node) -> Phase {
        let links = self.graph.links_into(&node.id);
        let nodes = self.graph.nodes.iter();
        let earlier: Vec<&Node> = nodes.filter(|n| links.contains(&n.id.as_str())).collect();
        let report = report_of(node);
        Phase {
            id: self.number(&node.id).unwrap_or_default(),
            title: format!("{} by {}", node.skill, node.teammate),
            category: category_of(node, self.around).as_str().to_string(),
            teammate: self.teammates(&node.teammate, &[]),
            skills: node.all_skills(),
            after: earlier.iter().filter_map(|n| self.number(&n.id)).collect(),
            when: None,
            inputs: earlier.iter().flat_map(|n| self.outputs(n)).collect(),
            done_when: format!(
                "`{report}` reports the complete work of this step, and `{REPO_CHECK}` passes."
            ),
            artifact: vec![report],
            edits: Edits::Artifact,
            fan_out: None,
            checks: vec!["artifacts".into(), REPO.into()],
            review: None,
            reviewers: Vec::new(),
            review_loop: None,
            gate: None,
            hooks: Default::default(),
            goal: self.graph.goal_of(node),
            rule: RULE.into(),
        }
    }
}

pub(super) fn choices_to_make(node: &Node) -> Vec<String> {
    [("skill", &node.skill), ("teammate", &node.teammate)]
        .into_iter()
        .filter(|(_, value)| value.trim().is_empty())
        .map(|(what, _)| format!("choose a {what}"))
        .collect()
}

pub(super) fn quoted(instructions: &str, mark: &str) -> Option<String> {
    let lines: Vec<String> = instructions
        .trim()
        .lines()
        .map(|line| format!("{mark}{line}").trim_end().to_string())
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn report_of(node: &Node) -> String {
    let skill = slug(&node.skill);
    format!("ai_docs/plans/{{{QUESTION}}}/{}-{skill}.md", node.id)
}

fn category_of(node: &Node, around: &Surroundings) -> Category {
    skill_category(around.skills, &node.skill).unwrap_or(Category::General)
}

fn main_category(phases: &[Phase]) -> String {
    let count = |category: &str| phases.iter().filter(|p| p.category == category).count();
    phases
        .iter()
        .rev()
        .map(|p| p.category.as_str())
        .max_by_key(|category| count(category))
        .unwrap_or(Category::General.as_str())
        .to_string()
}

fn fallback_of(primary: &str, needed: &[&str], around: &Surroundings) -> String {
    let own = around.roster.get(primary).map(|t| t.fallbacks.as_slice());
    let own = own.unwrap_or_default().iter().map(String::as_str);
    let can_do_the_work = |teammate: &Teammate| {
        let has = |tool: &&str| task::tool_refusal(teammate, tool).is_none();
        task::can_write_a_report(teammate) && needed.iter().all(has)
    };
    own.chain(GENERIC_LADDER)
        .filter(|name| *name != primary)
        .find(|name| around.roster.get(name).is_some_and(can_do_the_work))
        .unwrap_or(primary)
        .to_string()
}
