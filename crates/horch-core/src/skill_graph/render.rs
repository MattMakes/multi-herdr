use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use super::graph::{LinkType, SkillGraph};
use super::loader::Inputs;
use super::schema::{LinkClass, LogicGraph, Scene, SkillKind, SourceRef, Step, Topic};
use super::search::{search, tokenize, SearchRequest, SkillHit};
use crate::roster::ProjectFacts;

pub const LOAD_FIRST_MAX: usize = 3;
pub const LOAD_FIRST_MIN_SCORE: f64 = 1.8;
const LOAD_FIRST_MARGIN: f64 = 0.5;
const LOAD_FIRST_MIN_EVIDENCE: f64 = 4.0;
pub const TRIGGER_MAX_LINES: usize = 12;
pub const TRIGGER_MAX_BYTES: usize = 1600;
const CONDITION_MAX_CHARS: usize = 120;

pub fn resolve_load_first_skills(
    explicit: &[String],
    title: &str,
    snapshot: &str,
    persona: Option<&str>,
    project: Option<&ProjectFacts>,
    inputs: &Inputs,
) -> Vec<String> {
    let mut skills = explicit.to_vec();
    if skills.len() >= LOAD_FIRST_MAX {
        return skills;
    }
    for id in confident_matches(title, snapshot, persona, project, inputs) {
        if skills.len() < LOAD_FIRST_MAX && !skills.contains(&id) {
            skills.push(id);
        }
    }
    skills
}

fn confident_matches(
    title: &str,
    snapshot: &str,
    persona: Option<&str>,
    project: Option<&ProjectFacts>,
    inputs: &Inputs,
) -> Vec<String> {
    let ask = |query: &str, limit: usize| {
        let mut request = SearchRequest::new(query);
        request.persona = persona.map(str::to_owned);
        request.project = project.cloned();
        request.skill_limit = limit;
        search(inputs, &request)
            .map(|r| r.skills)
            .unwrap_or_default()
    };
    let by_title = ask(title, LOAD_FIRST_MAX + 1);
    let by_both: BTreeSet<String> = ask(&format!("{title}\n{snapshot}"), 10)
        .into_iter()
        .map(|h| h.id)
        .collect();
    let subjects = subject_names(title);
    by_title
        .iter()
        .enumerate()
        .take(LOAD_FIRST_MAX)
        .take_while(|(at, h)| is_confident(h, by_title.get(at + 1)))
        .map(|(_, h)| h.id.clone())
        .filter(|id| by_both.contains(id) && !subjects.contains(id))
        .collect()
}

fn text_score(hit: &SkillHit) -> f64 {
    hit.components.lexical + hit.components.specificity
}

fn is_confident(hit: &SkillHit, next: Option<&SkillHit>) -> bool {
    let text = text_score(hit);
    let next = next.map_or(0.0, text_score);
    text >= LOAD_FIRST_MIN_SCORE
        && hit.components.lexical >= LOAD_FIRST_MIN_EVIDENCE
        && text - next >= LOAD_FIRST_MARGIN
}

fn subject_names(title: &str) -> BTreeSet<String> {
    let quoted = title
        .split('`')
        .skip(1)
        .step_by(2)
        .map(|name| {
            name.to_ascii_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("-")
        });
    quoted.chain(tokenize(title)).collect()
}

struct TriggerCue<'a> {
    class: LinkClass,
    link: LinkType,
    depth: u32,
    skill: &'a str,
    phrase: &'a str,
    when: &'a str,
}

pub fn render_trigger_list(graph: &SkillGraph, persona: &str) -> String {
    let cues = persona_cues(graph, persona);
    let picked = pick_cues(&cues);
    let mut out = String::new();
    let mut shown = 0;
    for (cue, _) in cues.iter().zip(&picked).filter(|(_, p)| **p) {
        out.push_str(&trigger_line(cue));
        shown += 1;
    }
    if shown < cues.len() {
        let _ = writeln!(
            out,
            "...and {} more triggers. Find them: horch skills search \"<topic>\" --persona {persona}",
            cues.len() - shown
        );
    }
    out
}

type CueRound = fn(&TriggerCue, usize) -> bool;

const CUE_ROUNDS: [CueRound; 3] = [
    |cue, shown| cue.class == LinkClass::Gating && shown == 0,
    |_, shown| shown < 2,
    |_, _| true,
];

struct CuePicker<'a> {
    picked: Vec<bool>,
    per_skill: BTreeMap<&'a str, usize>,
    lines: usize,
    bytes: usize,
}

impl<'a> CuePicker<'a> {
    fn take(&mut self, index: usize, cue: &TriggerCue<'a>) -> bool {
        let len = trigger_line(cue).len();
        if self.lines == TRIGGER_MAX_LINES || self.bytes + len > TRIGGER_MAX_BYTES {
            return false;
        }
        self.picked[index] = true;
        self.lines += 1;
        self.bytes += len;
        *self.per_skill.entry(cue.skill).or_default() += 1;
        true
    }

    fn run_round(&mut self, cues: &[TriggerCue<'a>], round: CueRound) -> bool {
        for (index, cue) in cues.iter().enumerate() {
            let shown = self.per_skill.get(cue.skill).copied().unwrap_or(0);
            if !self.picked[index] && round(cue, shown) && !self.take(index, cue) {
                return false;
            }
        }
        true
    }
}

fn pick_cues(cues: &[TriggerCue]) -> Vec<bool> {
    let mut picker = CuePicker {
        picked: vec![false; cues.len()],
        per_skill: BTreeMap::new(),
        lines: 0,
        bytes: 0,
    };
    for round in CUE_ROUNDS {
        if !picker.run_round(cues, round) {
            break;
        }
    }
    picker.picked
}

fn trigger_line(cue: &TriggerCue) -> String {
    let words = cue.when.split_whitespace().collect::<Vec<_>>().join(" ");
    let condition: String = words.chars().take(CONDITION_MAX_CHARS).collect();
    format!("when {condition} -> horch skills read {}\n", cue.skill)
}

fn persona_cues<'a>(graph: &'a SkillGraph, persona: &'a str) -> Vec<TriggerCue<'a>> {
    let mut best: BTreeMap<&str, (LinkClass, LinkType)> = BTreeMap::new();
    for link in graph
        .links_of(persona)
        .filter(|l| l.link_type != LinkType::Blocks)
    {
        let key = (link.class, link.link_type);
        let entry = best.entry(link.skill.as_str()).or_insert(key);
        *entry = (*entry).min(key);
    }
    let mut seen = BTreeSet::new();
    let mut cues = Vec::new();
    for (skill, (class, link)) in best {
        let Some(logic) = graph.skills.get(skill).and_then(|n| n.logic.as_ref()) else {
            continue;
        };
        for t in &logic.triggers {
            if seen.insert((skill, t.phrase.as_str())) {
                cues.push(TriggerCue {
                    class,
                    link,
                    depth: t.depth,
                    skill,
                    phrase: &t.phrase,
                    when: &t.when,
                });
            }
        }
    }
    cues.sort_by_key(|c| (c.class, c.link, c.depth, c.skill, c.phrase));
    cues
}

pub fn render_step_map(logic: &LogicGraph) -> String {
    if logic.kind == SkillKind::Reference && logic.scenes.is_empty() {
        topic_map(logic)
    } else {
        step_map(logic)
    }
}

fn step_map(logic: &LogicGraph) -> String {
    let id = &logic.skill;
    let mut out = format!("--- STEP MAP ({id}) ---\n");
    push_intent(&mut out, logic);
    for scene in &logic.scenes {
        push_scene(&mut out, scene);
    }
    if !logic.topics.is_empty() {
        out.push_str("topics:\n");
        for topic in &logic.topics {
            push_topic(&mut out, topic);
        }
    }
    let _ = writeln!(out, "Report each step: horch ledger step {id} <step-id>");
    let _ = writeln!(
        out,
        "Report a skip: horch ledger step {id} <step-id> --status skipped --note \"<reason>\""
    );
    let _ = writeln!(out, "--- END STEP MAP ({id}) ---");
    out
}

fn topic_map(logic: &LogicGraph) -> String {
    let id = &logic.skill;
    let mut out = format!("--- TOPIC MAP ({id}) ---\n");
    push_intent(&mut out, logic);
    for topic in &logic.topics {
        push_topic(&mut out, topic);
    }
    let _ = writeln!(out, "--- END TOPIC MAP ({id}) ---");
    out
}

fn push_intent(out: &mut String, logic: &LogicGraph) {
    let kind = match logic.kind {
        SkillKind::Procedure => "procedure",
        SkillKind::Workflow => "workflow",
        SkillKind::Reference => "reference",
    };
    let _ = writeln!(out, "{kind}: {}", one_line(&logic.intent));
}

fn push_scene(out: &mut String, scene: &Scene) {
    let _ = writeln!(
        out,
        "scene {} ({}): {}",
        scene.id,
        format!("{:?}", scene.scene_type).to_uppercase(),
        one_line(&scene.goal)
    );
    for step in &scene.steps {
        push_step(out, step);
    }
}

fn push_step(out: &mut String, step: &Step) {
    let _ = writeln!(out, "  - {}", step.id);
    let _ = writeln!(out, "    when: {}", one_line(&step.when));
    let _ = writeln!(out, "    do: {}", one_line(&step.action));
    let _ = writeln!(out, "    check: {}", one_line(&step.check));
    if !step.needs.is_empty() {
        let _ = writeln!(out, "    needs: {}", step.needs.join(", "));
    }
    let optional = if step.optional { "yes" } else { "no" };
    let reason = if step.report_skip_reason {
        "required"
    } else {
        "not required"
    };
    let _ = writeln!(out, "    optional: {optional}; skip reason: {reason}");
    let _ = writeln!(out, "    see: {}", pointer(&step.source));
}

fn push_topic(out: &mut String, topic: &Topic) {
    let _ = writeln!(out, "  - {}: {}", topic.id, one_line(&topic.title));
    let triggers: Vec<String> = topic.triggers.iter().map(|t| one_line(t)).collect();
    let _ = writeln!(out, "    triggers: {}", triggers.join("; "));
    let _ = writeln!(out, "    see: {}", pointer(&topic.source));
}

fn pointer(source: &SourceRef) -> String {
    let sections = source.sections();
    if sections.is_empty() {
        return source.file.clone();
    }
    sections
        .iter()
        .map(|s| format!("{}#{}", source.file, one_line(s)))
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
