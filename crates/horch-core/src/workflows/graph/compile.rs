use std::collections::BTreeMap;

use super::team::count_of_phases;
use super::{Fallback, Graph, Node, Problem, Seat};
use crate::roster::Teammate;
use crate::skill_graph::Category;
use crate::taskledger::map::runs_on::RunsOn;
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
use crate::workflows::work::{decided, Work};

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
                let phases = compiler.new_phases(node);
                texts = dedup(phases.iter().flat_map(|p| phase_texts(p, around)).collect());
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
        let phases: Vec<Phase> = order
            .iter()
            .flat_map(|node| compiler.new_phases(node))
            .collect();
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
            deliverables: phases.iter().flat_map(Phase::outputs).collect(),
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
    pub(super) graph: &'a Graph,
    original: Option<&'a Workflow>,
    pub(super) around: &'a Surroundings<'a>,
    numbers: BTreeMap<&'a str, Vec<String>>,
}

impl<'a> Compiler<'a> {
    pub(super) fn of(
        graph: &'a Graph,
        original: Option<&'a Workflow>,
        around: &'a Surroundings<'a>,
    ) -> Compiler<'a> {
        let mut last = original.map_or(0, |workflow| highest_id(&workflow.phases));
        let mut numbers_of = |node: &Node| match &node.phase {
            Some(phase) => vec![phase.clone()],
            None => {
                let first = last + 1;
                last += count_of_phases(node);
                (first..=last).map(|id| format!("{id:02}")).collect()
            }
        };
        let order = graph.order().unwrap_or_default();
        let numbers = order
            .into_iter()
            .map(|node| (node.id.as_str(), numbers_of(node)))
            .collect();
        Compiler {
            graph,
            original,
            around,
            numbers,
        }
    }

    pub(super) fn numbers(&self, node: &str) -> &[String] {
        self.numbers.get(node).map_or(&[], Vec::as_slice)
    }

    pub(super) fn last_number(&self, node: &str) -> Option<String> {
        self.numbers(node).last().cloned()
    }

    pub(super) fn node_with(&self, number: &str) -> Option<String> {
        let mut numbers = self.numbers.iter();
        let (node, _) = numbers.find(|(_, found)| found.iter().any(|id| id == number))?;
        Some(node.to_string())
    }

    fn phase_of_the_original(&self, node: &Node) -> Option<&'a Phase> {
        let phase = node.phase.as_ref()?;
        self.original?.phases.iter().find(|p| p.id == *phase)
    }

    pub(super) fn outputs(&self, node: &Node) -> Vec<String> {
        if node.phase.is_some() {
            let phase = self.phase_of_the_original(node);
            return phase.map(Phase::outputs).unwrap_or_default();
        }
        if let Some(team) = &node.team {
            return self.outputs_of_a_team(node, team);
        }
        match &node.orchestrator {
            Some(_) => self
                .last_number(&node.id)
                .iter()
                .map(|id| decided(id))
                .collect(),
            None => vec![report_of(node)],
        }
    }

    pub(super) fn teammates_of_a_step(&self, node: &Node) -> Teammates {
        let phase = self.phase_of_the_original(node);
        if let Some(phase) = phase.filter(|phase| phase.teammate.primary == node.teammate) {
            let own = node.fallback.teammate.clone();
            return Teammates {
                primary: node.teammate.clone(),
                fallback: own.unwrap_or_else(|| phase.teammate.fallback.clone()),
            };
        }
        let needed: &[&str] = match phase.is_some_and(|p| p.edits.changes_the_product()) {
            true => &["Edit"],
            false => &[],
        };
        self.teammates(&node.teammate, &node.fallback, needed)
    }

    pub(super) fn teammates(&self, primary: &str, own: &Fallback, needed: &[&str]) -> Teammates {
        let own = own.teammate.clone();
        Teammates {
            primary: primary.to_string(),
            fallback: own.unwrap_or_else(|| fallback_of(primary, needed, self.around)),
        }
    }

    pub(super) fn nodes_before(&self, node: &Node) -> Vec<&'a Node> {
        let links = self.graph.links_into(&node.id);
        let nodes = self.graph.nodes.iter();
        nodes.filter(|n| links.contains(&n.id.as_str())).collect()
    }

    pub(super) fn new_phases(&self, node: &Node) -> Vec<Phase> {
        if let Some(step) = &node.orchestrator {
            return vec![self.decision(node, step)];
        }
        match &node.team {
            Some(team) => self.phases_of_a_team(node, team),
            None => vec![self.new_phase(node)],
        }
    }

    fn new_phase(&self, node: &Node) -> Phase {
        let earlier = self.nodes_before(node);
        let report = report_of(node);
        Phase {
            id: self.last_number(&node.id).unwrap_or_default(),
            title: format!("{} by {}", node.skill, node.teammate),
            category: category_of(node, self.around).as_str().to_string(),
            teammate: self.teammates_of_a_step(node),
            skills: node.all_skills(),
            after: earlier
                .iter()
                .filter_map(|n| self.last_number(&n.id))
                .collect(),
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
            runs_on: choice_of(&node.runs_on, &node.fallback),
            work: Work::Step,
            node: Some(node.id.clone()),
        }
    }
}

pub(super) fn choices_to_make(node: &Node) -> Vec<String> {
    if let Some(step) = &node.orchestrator {
        let is_empty = step.prompt.trim().is_empty();
        return is_empty
            .then(|| "write the prompt of the orchestrator".to_string())
            .into_iter()
            .collect();
    }
    if let Some(team) = &node.team {
        return team.choices_to_make();
    }
    let mut texts: Vec<String> = [("skill", &node.skill), ("teammate", &node.teammate)]
        .into_iter()
        .filter(|(_, value)| value.trim().is_empty())
        .map(|(what, _)| format!("choose a {what}"))
        .collect();
    texts.extend(node.runs_on.unknown_harness());
    texts.extend(node.fallback.runs_on.unknown_harness());
    texts
}

pub(super) fn choice_of(primary: &Seat, fallback: &Fallback) -> RunsOn {
    RunsOn {
        primary: primary.choice().unwrap_or_default(),
        fallback: fallback.runs_on.choice().unwrap_or_default(),
    }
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

pub(super) fn category_of(node: &Node, around: &Surroundings) -> Category {
    let skills = node.all_skills();
    let first = skills.first();
    first
        .and_then(|skill| skill_category(around.skills, skill))
        .unwrap_or(Category::General)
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

pub(in crate::workflows) fn fallback_of(
    primary: &str,
    needed: &[&str],
    around: &Surroundings,
) -> String {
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
