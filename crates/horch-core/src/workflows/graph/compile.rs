use std::collections::BTreeMap;

use super::{Graph, Node, Problem};
use crate::roster::Teammate;
use crate::skill_graph::Category;
use crate::taskledger::map::{skill_category, GENERIC_LADDER};
use crate::workflows::checks::REPO;
use crate::workflows::schema::{
    Edits, Fire, Phase, Question, QuestionType, Scalar, Teammates, Web, Workflow, FORMAT_VERSION,
    REPO_CHECK,
};
use crate::workflows::slug::QUESTION;
use crate::workflows::text::{dedup, slug};
use crate::workflows::validate::{phase_texts, task, Surroundings};

const RULE: &str = "Read each report that step 1 names before you start. Do only the work of this step, because each later step has its own ticket. When the work changes files of the project, commit them. Your report says what you did, what you decided and what a later step needs to know.";

impl Graph {
    pub fn problems(&self, around: &Surroundings) -> Vec<Problem> {
        let mut found = Vec::new();
        if self.description.trim().is_empty() {
            let text = "it has no description: say in 1 or 2 sentences when to use it";
            found.push(Problem::of_graph(text));
        }
        for node in &self.nodes {
            let texts = self.texts_about(node, around);
            found.extend(texts.into_iter().map(|t| Problem::of_node(&node.id, t)));
        }
        found
    }

    fn texts_about(&self, node: &Node, around: &Surroundings) -> Vec<String> {
        let empty: Vec<String> = [("skill", &node.skill), ("teammate", &node.teammate)]
            .into_iter()
            .filter(|(_, value)| value.trim().is_empty())
            .map(|(what, _)| format!("choose a {what}"))
            .collect();
        if !empty.is_empty() {
            return empty;
        }
        let phase = self.phase(node, &BTreeMap::new(), around);
        dedup(phase_texts(&phase, around))
    }

    pub fn compile(&self, around: &Surroundings) -> Result<Workflow, Vec<Problem>> {
        let order = self
            .require_form()
            .map_err(|error| error.problems())
            .map(|()| self.order().unwrap_or_default())?;
        let problems = self.problems(around);
        if !problems.is_empty() {
            return Err(problems);
        }
        let numbers: BTreeMap<&str, String> = order
            .iter()
            .enumerate()
            .map(|(at, node)| (node.id.as_str(), format!("{:02}", at + 1)))
            .collect();
        let phases = order
            .iter()
            .map(|node| self.phase(node, &numbers, around))
            .collect();
        Ok(self.workflow(phases))
    }

    fn workflow(&self, phases: Vec<Phase>) -> Workflow {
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

    fn folder_question(&self) -> Question {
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

    fn phase(&self, node: &Node, numbers: &BTreeMap<&str, String>, around: &Surroundings) -> Phase {
        let earlier = || self.nodes.iter().filter(|n| self.is_link(&n.id, &node.id));
        let report = report_of(node);
        Phase {
            id: numbers.get(node.id.as_str()).cloned().unwrap_or_default(),
            title: format!("{} by {}", node.skill, node.teammate),
            category: category_of(node, around).as_str().to_string(),
            teammate: Teammates {
                primary: node.teammate.clone(),
                fallback: fallback_of(&node.teammate, around),
            },
            skills: vec![node.skill.clone()],
            after: earlier()
                .filter_map(|n| numbers.get(n.id.as_str()).cloned())
                .collect(),
            when: None,
            inputs: earlier().map(report_of).collect(),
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
            goal: self.goal_of(node),
            rule: RULE.into(),
        }
    }

    fn is_link(&self, from: &str, to: &str) -> bool {
        self.before(to).any(|id| id == from)
    }

    fn goal_of(&self, node: &Node) -> String {
        let goal = format!(
            "Use the skill `{}` for the request of the operator. This is 1 step of the workflow \"{}\".",
            node.skill, self.name
        );
        let instructions = node.instructions.trim();
        if instructions.is_empty() {
            return goal;
        }
        let quoted: Vec<String> = instructions
            .lines()
            .map(|line| format!("> {line}").trim_end().to_string())
            .collect();
        format!(
            "{goal} Follow these instructions of the operator for the step:\n\n{}",
            quoted.join("\n")
        )
    }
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

fn fallback_of(primary: &str, around: &Surroundings) -> String {
    let own = around.roster.get(primary).map(|t| t.fallbacks.as_slice());
    let own = own.unwrap_or_default().iter().map(String::as_str);
    let can_stand_in = |name: &&str| {
        let teammate: Option<&Teammate> = around.roster.get(name);
        *name != primary && teammate.is_some_and(task::can_write_a_report)
    };
    own.chain(GENERIC_LADDER)
        .find(can_stand_in)
        .unwrap_or(primary)
        .to_string()
}
