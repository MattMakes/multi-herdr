use std::fmt::Write;

use super::schema::{LogicGraph, Scene, SkillKind, SourceRef, Step, Topic};

pub fn render_step_map(logic: &LogicGraph) -> String {
    match logic.kind {
        SkillKind::Reference => topic_map(logic),
        SkillKind::Procedure | SkillKind::Workflow => step_map(logic),
    }
}

fn step_map(logic: &LogicGraph) -> String {
    let id = &logic.skill;
    let mut out = format!("--- STEP MAP ({id}) ---\n");
    push_intent(&mut out, logic);
    for scene in &logic.scenes {
        push_scene(&mut out, scene);
    }
    let _ = writeln!(out, "Report each step: horch ledger step {id} <step-id>");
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
}

fn push_topic(out: &mut String, topic: &Topic) {
    let _ = writeln!(out, "  - {}: {}", topic.id, one_line(&topic.title));
    let triggers: Vec<String> = topic.triggers.iter().map(|t| one_line(t)).collect();
    let _ = writeln!(out, "    triggers: {}", triggers.join("; "));
    let _ = writeln!(out, "    see: {}", pointer(&topic.source));
}

fn pointer(source: &SourceRef) -> String {
    match &source.section {
        Some(section) => format!("{}#{}", source.file, one_line(section)),
        None => source.file.clone(),
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
