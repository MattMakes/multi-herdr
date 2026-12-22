use std::fs;
use std::path::Path;

fn read_repo_file(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn section<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text
        .find(start)
        .unwrap_or_else(|| panic!("missing section start {start:?}"));
    let rest = &text[from + start.len()..];
    let to = rest.find(end).unwrap_or(rest.len());
    &rest[..to]
}

fn positions_in_order(text: &str, needles: &[&str]) -> Vec<usize> {
    let positions: Vec<usize> = needles
        .iter()
        .map(|n| {
            text.find(n)
                .unwrap_or_else(|| panic!("missing {n:?} in text"))
        })
        .collect();
    for pair in positions.windows(2) {
        assert!(
            pair[0] < pair[1],
            "out of order: {needles:?} at {positions:?}"
        );
    }
    positions
}

fn rg_commands(detection: &str) -> Vec<String> {
    detection
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|span| span.starts_with("rg "))
        .map(str::to_string)
        .collect()
}

const SKILL: &str = "skills/godot-hfr-hunt/SKILL.md";
const DETECTION: &str = "skills/godot-hfr-hunt/references/detection.md";
const REPORTS: [&str; 5] = [
    "ai_docs/reports/godot-hfr/1-script-cpu.md",
    "ai_docs/reports/godot-hfr/2-render-gpu.md",
    "ai_docs/reports/godot-hfr/3-physics-servers-threads.md",
    "ai_docs/reports/godot-hfr/4-measure-harness.md",
    "ai_docs/reports/godot-hfr/5-native-memory-hitches.md",
];

#[test]
fn grs_19_hfr_hunt_skill_md_orders_the_five_workflow_steps() {
    let text = read_repo_file(SKILL);
    let steps = [
        "1. **Uncap.**",
        "2. **Run the harness.**",
        "3. **Read the percentiles.**",
        "4. **Classify the hot spot.**",
        "5. **Apply the matching technique.**",
    ];
    positions_in_order(&text, &steps);

    let harness = section(&text, steps[1], steps[2]);
    assert!(harness.contains("scripts/hfr_bench.py"));
    assert!(harness.contains("references/measure-harness.md"));

    let classify = section(&text, steps[3], steps[4]);
    let classes = [
        ("Script CPU", "references/script-cpu.md"),
        ("Render thread", "references/render-gpu.md"),
        ("GPU", "references/render-gpu.md"),
        ("Physics", "references/physics-servers-threads.md"),
        ("Spikes", "references/native-memory-hitches.md"),
    ];
    let labels: Vec<String> = classes.iter().map(|(c, _)| format!("**{c}**")).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    positions_in_order(classify, &labels);
    for (label, (class, reference)) in labels.iter().zip(classes) {
        let row = section(classify, label, "\n");
        assert!(row.contains(reference), "{class} row lacks {reference}");
    }
    assert!(classify.contains("references/detection.md"));

    let apply = section(&text, steps[4], "\n## ");
    assert!(apply.contains("hfr_bench.py compare"));
}

#[test]
fn grs_21_hfr_detection_reference_groups_every_report_search_by_class() {
    let text = read_repo_file(DETECTION);

    let classes = [
        "## Script CPU",
        "## Render thread",
        "## GPU",
        "## Physics",
        "## Spikes",
    ];
    positions_in_order(&text, &classes);

    let mut commands = Vec::new();
    for report in REPORTS {
        let body = read_repo_file(report);
        let found = rg_commands(section(&body, "\n## Detection\n", "\n## "));
        commands.extend(found);
    }
    assert!(commands.len() >= 20, "{} rg commands", commands.len());
    for command in &commands {
        assert!(
            text.contains(command.as_str()),
            "detection.md lacks `{command}`"
        );
    }
}
