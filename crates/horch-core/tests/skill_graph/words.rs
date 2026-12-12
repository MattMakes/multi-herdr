use horch_core::skill_graph::search::TeammateClass;
use horch_core::skill_graph::validate::LogicWarning;

use super::golden::{golden_queries, Needs};
use super::*;

#[test]
fn search_tokenize_lowercases_keeps_hyphenated_ids_and_drops_stop_words() {
    assert_eq!(
        tokenize("Fix the Audio-Review, then TEST! -x- complexity-sweep"),
        ["fix", "audio-review", "test", "x", "complexity-sweep"]
    );
    assert_eq!(tokenize("audio_review: a/b"), ["audio", "review", "b"]);
    assert!(tokenize("the and of to a").is_empty());
}

#[test]
fn search_tokenize_drops_digit_only_tokens_and_common_ticket_words() {
    assert_eq!(
        tokenize("Make the 11 new tests pass 2 times via x86 within 516"),
        ["tests", "pass", "times", "x86"]
    );
}

const LISTS: &str = "schema_version: 1
synonyms:
  - [perf, performance]
  - [sfx, sound effect]
fold_exceptions:
  - [missing, miss]
";

fn lists_path() -> PathBuf {
    PathBuf::from("lists/synonyms.yaml")
}

fn inputs_with(f: &Fixture, lists: &str) -> Inputs {
    let mut inputs = f.inputs();
    inputs.word_lists = WordListSource::new(&lists_path(), lists);
    inputs
}

fn query_with(f: &Fixture, text: &str) -> SearchResponse {
    Searcher::new(&inputs_with(f, LISTS))
        .search(&SearchRequest::new(text))
        .unwrap()
}

fn endings_corpus() -> Fixture {
    let f = Fixture::new();
    f.described("a-reader", "Review the draft.", None);
    f.described("b-packer", "Batch the jobs.", None);
    f.described("c-tracker", "Dependency of the crate.", None);
    f.described("d-painter", "Render the scene.", None);
    f.described("e-shipper", "Deploy the site.", None);
    f.described("f-texter", "Format a string.", None);
    f.described("g-finder", "Find missing files.", None);
    f.described("h-scorer", "Count a miss.", None);
    f
}

fn assert_finds(f: &Fixture, query: &str, skill: &str) {
    let got = query_with(f, query);
    assert_eq!(ids(&got), [skill], "query {query:?}");
}

#[test]
fn mut_23_a_plural_with_s_finds_the_base_word() {
    assert_finds(&endings_corpus(), "reviews", "a-reader");
}

#[test]
fn mut_23_a_plural_with_es_finds_the_base_word() {
    assert_finds(&endings_corpus(), "batches", "b-packer");
}

#[test]
fn mut_23_a_plural_with_ies_finds_the_base_word() {
    assert_finds(&endings_corpus(), "dependencies", "c-tracker");
}

#[test]
fn mut_23_an_ing_form_finds_the_base_word() {
    assert_finds(&endings_corpus(), "rendering", "d-painter");
}

#[test]
fn mut_23_an_ed_form_finds_the_base_word() {
    assert_finds(&endings_corpus(), "deployed", "e-shipper");
}

#[test]
fn mut_24_an_ending_stays_when_its_stem_is_not_a_word_of_the_corpus() {
    let f = endings_corpus();
    assert_finds(&f, "string", "f-texter");
    assert_eq!(ids(&query_with(&f, "str")), Vec::<&str>::new());
}

#[test]
fn mut_25_a_pair_on_the_exception_list_stays_apart() {
    let f = endings_corpus();
    assert_finds(&f, "missing", "g-finder");
    assert_finds(&f, "miss", "h-scorer");
}

#[test]
fn a_skill_id_is_matched_whole_before_folding() {
    let f = Fixture::new();
    f.described("checks", "Run the lint.", None);
    f.described("a-checker", "Check the code.", None);
    assert_eq!(ids(&query_with(&f, "checks")), ["checks"]);
}

fn tuners() -> Fixture {
    let f = Fixture::new();
    f.described("aa-tuner", "Tune performance.", None);
    f.described("bb-tuner", "Tune perf.", None);
    f.described("cc-other", "Plain text.", None);
    f
}

#[test]
fn mut_26_a_synonym_finds_its_group_below_an_exact_match() {
    assert_eq!(
        ids(&query_with(&tuners(), "perf")),
        ["bb-tuner", "aa-tuner"]
    );
}

#[test]
fn mut_26_a_phrase_synonym_finds_the_skill_that_writes_the_phrase() {
    let f = Fixture::new();
    f.described("aa-mixer", "Mix the sound effect.", None);
    f.described("bb-mixer", "Mix the sfx.", None);
    f.described("cc-other", "Mix the music.", None);
    assert_eq!(ids(&query_with(&f, "sfx")), ["bb-mixer", "aa-mixer"]);
}

#[test]
fn a_phrase_in_the_query_finds_the_skill_that_writes_its_synonym() {
    let f = Fixture::new();
    f.described("aa-mixer", "Mix the sound effect.", None);
    f.described("bb-mixer", "Mix the sfx.", None);
    f.described("cc-other", "Mix the music.", None);
    let got = query_with(&f, "sound effect");
    assert_eq!(ids(&got), ["aa-mixer", "bb-mixer"]);
    assert!(
        got.skills[1].reason.contains("sound effect as sfx"),
        "{:?}",
        got.skills[1].reason
    );
}

#[test]
fn mut_27_a_skill_with_the_word_and_its_synonym_scores_the_larger_not_the_sum() {
    let f = Fixture::new();
    f.described("aa-plain", "Tune perf quickly.", None);
    f.described("bb-both", "Tune perf performance.", None);
    for n in 0..8 {
        f.described(&format!("filler-{n}"), "Plain text here.", None);
    }
    let got = query_with(&f, "perf");
    assert_eq!(ids(&got), ["aa-plain", "bb-both"]);
    assert_eq!(got.skills[0].score, got.skills[1].score);
}

#[test]
fn mut_41_the_reason_names_the_synonym_that_matched() {
    let got = query_with(&tuners(), "perf");
    let hit = &got.skills[1];
    assert_eq!(hit.id, "aa-tuner");
    assert!(
        hit.reason.contains("perf as performance"),
        "{:?}",
        hit.reason
    );
}

#[test]
fn mut_41_a_synonym_match_counts_in_matched() {
    let got = query_with(&tuners(), "perf tune");
    let hit = got.skills.iter().find(|h| h.id == "aa-tuner").unwrap();
    assert_eq!(hit.matched, 2, "{hit:?}");
}

const UNHELD_LISTS: &str =
    "schema_version: 1\nsynonyms:\n  - [alpha, beta]\n  - [quokka, wombat]\nfold_exceptions: []\n";

fn checked_in(lists: &str, catalog_corpus: bool) -> CheckReport {
    let f = Fixture::standard();
    let mut inputs = inputs_with(&f, lists);
    inputs.catalog_corpus = catalog_corpus;
    check(&inputs, &Targets::default())
}

fn checked(lists: &str) -> CheckReport {
    checked_in(lists, true)
}

#[test]
fn a_term_that_a_skills_dir_corpus_does_not_hold_is_no_warning() {
    let report = checked_in(UNHELD_LISTS, false);
    assert!(report.problems.is_empty(), "{:#?}", report.problems);
    assert!(
        report.logic_warnings.is_empty(),
        "{:#?}",
        report.logic_warnings
    );
}

#[test]
fn mut_40_a_synonym_term_in_2_groups_is_refused() {
    let report = checked(
        "schema_version: 1\nsynonyms:\n  - [alpha, beta]\n  - [gamma, alpha]\nfold_exceptions: []\n",
    );
    assert_one_problem(&report, &lists_path(), 4, &["alpha", "2 groups"]);
}

#[test]
fn mut_40_a_group_of_1_term_is_refused() {
    let report = checked(
        "schema_version: 1\nsynonyms:\n  - [alpha, beta]\n  - [gamma]\nfold_exceptions: []\n",
    );
    assert_one_problem(&report, &lists_path(), 4, &["gamma", "2 terms"]);
}

#[test]
fn a_synonym_term_that_is_twice_in_1_group_is_refused_as_a_repeat() {
    let report = checked(
        "schema_version: 1\nsynonyms:\n  - [alpha, beta]\n  - [gamma, gamma]\nfold_exceptions: []\n",
    );
    assert_one_problem(&report, &lists_path(), 4, &["gamma", "twice in 1 group"]);
}

fn warnings(report: &CheckReport) -> Vec<&LogicWarning> {
    report
        .logic_warnings
        .iter()
        .filter(|w| w.file == lists_path())
        .collect()
}

#[test]
fn mut_40_a_term_that_no_document_holds_is_a_warning_not_a_problem() {
    let report = checked(UNHELD_LISTS);
    assert!(report.problems.is_empty(), "{:#?}", report.problems);
    let got: Vec<(LogicWarningKind, usize, &str)> = warnings(&report)
        .iter()
        .map(|w| (w.kind, w.line, w.message.as_str()))
        .collect();
    assert_eq!(got.len(), 2, "{got:#?}");
    for (term, (kind, line, message)) in ["quokka", "wombat"].iter().zip(&got) {
        assert_eq!(*kind, LogicWarningKind::UnheldTerm, "{term}");
        assert_eq!(*line, 4, "{term}");
        assert!(message.contains(term), "{term} not in {message:?}");
    }
}

#[test]
fn the_word_lists_refuse_a_wrong_schema_version_and_an_unknown_key() {
    let report = checked("schema_version: 2\nsynonyms:\n  - [alpha, beta]\nfold_exceptions: []\n");
    assert_one_problem(&report, &lists_path(), 1, &["schema_version", "2"]);
    let report = checked(
        "schema_version: 1\nsynonyms:\n  - [alpha, beta]\nfold_exceptions: []\nstems: []\n",
    );
    assert_one_problem(&report, &lists_path(), 5, &["stems"]);
}

#[test]
fn a_wrong_schema_version_is_reported_on_the_line_that_holds_it() {
    let report = checked(
        "# word lists\n\nschema_version: 2\nsynonyms:\n  - [alpha, beta]\nfold_exceptions: []\n",
    );
    assert_one_problem(&report, &lists_path(), 3, &["schema_version", "2"]);
}

#[test]
fn a_term_that_does_not_survive_the_tokenizer_is_refused() {
    let report =
        checked("schema_version: 1\nsynonyms:\n  - [alpha, The Beta]\nfold_exceptions: []\n");
    assert_one_problem(&report, &lists_path(), 3, &["The Beta", "tokenizer"]);
}

#[test]
fn the_exception_list_is_checked_with_the_same_rules() {
    let report = checked(
        "schema_version: 1\nsynonyms:\n  - [alpha, beta]\nfold_exceptions:\n  - [alpha]\n  - [beta, Bet]\n",
    );
    let shown: Vec<(usize, &str)> = report
        .problems
        .iter()
        .map(|p| (p.line, p.message.as_str()))
        .collect();
    assert_eq!(shown.len(), 2, "{shown:#?}");
    assert_eq!(shown[0].0, 5, "{shown:#?}");
    assert!(shown[0].1.contains("2 words"), "{shown:#?}");
    assert_eq!(shown[1].0, 6, "{shown:#?}");
    assert!(shown[1].1.contains("Bet"), "{shown:#?}");
}

#[test]
fn a_broken_word_list_file_is_reported_by_the_search() {
    let f = Fixture::standard();
    let got = Searcher::new(&inputs_with(&f, "schema_version: 1\nsynonyms: [\n"))
        .search(&SearchRequest::new("alpha"))
        .unwrap();
    assert!(
        got.problems.iter().any(|p| p.file == lists_path()),
        "{:#?}",
        got.problems
    );
}

fn bundled_inputs() -> Inputs {
    let catalog = horch_core::skills::SkillCatalog::bundled().unwrap();
    let roster = horch_core::roster::Roster::builtin().unwrap();
    Inputs::load(
        SkillsFrom::Catalog(&catalog),
        TeammatesFrom::Roster(&roster),
    )
    .unwrap()
}

#[test]
fn the_bundled_word_lists_have_no_problem_and_no_unheld_term() {
    let report = check(&bundled_inputs(), &Targets::default());
    let file = WordListSource::bundled().path;
    let problems: Vec<_> = report.problems.iter().filter(|p| p.file == file).collect();
    assert!(problems.is_empty(), "{problems:#?}");
    let unheld: Vec<_> = report
        .logic_warnings
        .iter()
        .filter(|w| w.file == file)
        .collect();
    assert!(unheld.is_empty(), "{unheld:#?}");
}

fn forms_misses(searcher: &Searcher, q: &super::golden::GoldenQuery) -> Vec<String> {
    let mut misses = Vec::new();
    let mut request = SearchRequest::new(&q.query);
    request.eligibility = true;
    let response = searcher.search(&request).unwrap();
    let top: Vec<&str> = ids(&response).into_iter().take(3).collect();
    if !q.skills.iter().all(|s| top.contains(&s.as_str())) {
        misses.push(format!("{}: {:?} not all in {top:?}", q.id, q.skills));
    }
    let top: Vec<(&str, Option<TeammateClass>)> = response
        .teammates
        .iter()
        .take(3)
        .map(|t| (t.name.as_str(), t.class))
        .collect();
    for teammate in &q.teammates {
        if !top.contains(&(teammate.as_str(), Some(TeammateClass::Eligible))) {
            misses.push(format!("{}: {teammate} not eligible in {top:?}", q.id));
        }
    }
    misses
}

const KNOWN_FORMS_MISSES: [&str; 2] = ["g03", "g04"];

#[test]
fn every_forms_golden_query_has_its_skills_and_eligible_teammates_in_the_top_3() {
    let searcher = Searcher::new(&bundled_inputs());
    let mut misses = Vec::new();
    let mut known_hits = Vec::new();
    for q in golden_queries().iter().filter(|q| q.needs == Needs::Forms) {
        let found = forms_misses(&searcher, q);
        match (
            KNOWN_FORMS_MISSES.contains(&q.id.as_str()),
            found.is_empty(),
        ) {
            (true, true) => known_hits.push(q.id.clone()),
            (false, false) => misses.extend(found),
            (true, false) | (false, true) => {}
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
    assert!(
        known_hits.is_empty(),
        "{known_hits:?} pass now: remove them from KNOWN_FORMS_MISSES"
    );
}

#[test]
fn mut_26_sfx_finds_godot_sound_design_through_its_synonym_in_the_top_5() {
    let searcher = Searcher::new(&bundled_inputs());
    for query in [
        "sfx",
        "Add sfx for the jump and the coin pickup in the Godot game",
    ] {
        let response = searcher.search(&SearchRequest::new(query)).unwrap();
        let top: Vec<&str> = ids(&response).into_iter().take(5).collect();
        let hit = response.skills[..top.len()]
            .iter()
            .find(|h| h.id == "godot-sound-design")
            .unwrap_or_else(|| panic!("{query:?}: godot-sound-design not in {top:?}"));
        assert!(
            hit.reason.contains("sfx as sound effect"),
            "{query:?}: {:?}",
            hit.reason
        );
    }
}

#[test]
fn a_synonym_found_only_in_a_description_is_no_key_match() {
    let got = query_with(&tuners(), "perf");
    let hit = &got.skills[1];
    assert_eq!(hit.id, "aa-tuner");
    assert!(!hit.key_match, "{hit:?}");
    assert_eq!(hit.key_matched, 0, "{hit:?}");
}

#[test]
fn a_skill_that_holds_the_word_as_strongly_as_its_synonym_is_credited_to_the_word() {
    let f = Fixture::new();
    f.described("aa-mixer", "Sfx sound effect.", None);
    for n in 0..6 {
        f.described(&format!("filler-{n}"), "Plain text here.", None);
    }
    let got = query_with(&f, "sfx");
    assert_eq!(ids(&got), ["aa-mixer"]);
    assert_eq!(got.skills[0].reason, "description matches sfx");
}
