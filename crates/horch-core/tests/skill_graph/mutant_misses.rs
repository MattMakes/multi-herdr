use super::*;

fn plain_corpus(skills: &[(&str, &str)]) -> Fixture {
    let f = Fixture::new();
    for (id, description) in skills {
        f.described(id, description, None);
    }
    for n in 0..4 {
        f.described(&format!("filler-{n:02}"), "Plain filler text.", None);
    }
    f
}

fn search_with_lists(f: &Fixture, lists: &str, query: &str) -> SearchResponse {
    let mut inputs = f.inputs();
    inputs.word_lists = WordListSource::new(&PathBuf::from("lists/synonyms.yaml"), lists);
    Searcher::new(&inputs)
        .search(&SearchRequest::new(query))
        .unwrap()
}

fn lists(group: &str) -> String {
    format!("schema_version: 1\nsynonyms:\n  - [{group}]\nfold_exceptions: []\n")
}

#[test]
fn mut_80_a_synonym_finds_a_skill_whose_only_cue_for_it_is_its_1_word_id() {
    let f = plain_corpus(&[("sound", "Plain text here.")]);
    let got = search_with_lists(&f, &lists("sfx, sound"), "sfx");
    assert_eq!(ids(&got), ["sound"]);
}

#[test]
fn mut_80_a_synonym_with_a_hyphen_finds_the_skill_whose_id_is_that_word() {
    let f = plain_corpus(&[("aa-sound", "Plain text here.")]);
    let got = search_with_lists(&f, &lists("sfx, aa-sound"), "sfx");
    assert_eq!(ids(&got), ["aa-sound"]);
}

#[test]
fn mut_81_a_phrase_synonym_that_the_skill_holds_whole_scores_half_of_the_word_itself() {
    let f = plain_corpus(&[("aa-mixer", "Mix the sfx.")]);
    let lists = lists("sfx, sound effect");
    let by_phrase = search_with_lists(&f, &lists, "sound effect");
    let by_word = search_with_lists(&f, &lists, "sfx");
    let phrase_hit = &by_phrase.skills[0];
    let word_hit = &by_word.skills[0];
    assert_eq!(phrase_hit.id, "aa-mixer");
    assert_eq!(word_hit.id, "aa-mixer");
    let expected = 0.5 * word_hit.components.lexical;
    assert!(
        (phrase_hit.components.lexical - expected).abs() < 1e-9,
        "{phrase_hit:?} {word_hit:?}"
    );
}

#[test]
fn mut_82_a_persona_link_gives_the_link_strength_times_half_to_the_skill() {
    let mut request = SearchRequest::new("review");
    request.persona = Some("sec-dev".into());
    let response = Fixture::corpus().search(&request);
    let persona = |id: &str| {
        response
            .skills
            .iter()
            .find(|h| h.id == id)
            .unwrap()
            .components
            .persona
    };
    assert_eq!(persona("security-review"), 0.5);
    assert_eq!(persona("code-review"), 0.2);
    assert_eq!(persona("audio-review"), 0.0);
}

#[test]
fn mut_83_the_persona_link_of_a_skill_that_it_names_twice_is_the_stronger_one() {
    let f = Fixture::new();
    f.described("dup", "Plain dup text.", None);
    f.teammate("twice", "skills: [dup]\nskills_when:\n  \"*.rs\": [dup]\n");
    let mut request = SearchRequest::new("dup");
    request.persona = Some("twice".into());
    let response = f.search(&request);
    assert_eq!(response.skills[0].link.as_deref(), Some("expects"));
}

#[test]
fn mut_84_a_query_that_holds_the_phrase_of_a_teammate_name_adds_its_phrase_score() {
    let f = Fixture::new();
    f.described("aa-skill", "Plain text.", None);
    f.teammate("quince-press", "skills: [aa-skill]\n");
    let response = f.query("quince press");
    let hit = response
        .teammates
        .iter()
        .find(|t| t.name == "quince-press")
        .unwrap();
    assert!(hit.components.specificity > 0.0, "{hit:?}");
    assert!((hit.score - hit.components.total()).abs() < 1e-9, "{hit:?}");
}

fn marmalade_teammates(when: &str) -> Vec<String> {
    let f = Fixture::new();
    f.described("marmalade", "Plain jar text.", None);
    for n in 0..4 {
        f.described(&format!("filler-{n:02}"), "Plain filler text.", None);
    }
    f.teammate(
        "cond-dev",
        &format!("skills: [marmalade]\nskill_links:\n  marmalade:\n    when: [{when}]\n"),
    );
    f.teammate("free-dev", "skills: [marmalade]\n");
    f.query("marmalade")
        .teammates
        .iter()
        .map(|t| t.name.clone())
        .collect()
}

#[test]
fn mut_85_a_ticket_keyword_link_that_the_query_holds_ranks_above_an_unconditional_link() {
    assert_eq!(
        marmalade_teammates("{ticket_keyword: marmalade}"),
        ["cond-dev", "free-dev"]
    );
}

#[test]
fn mut_85_an_event_link_that_the_query_holds_ranks_above_an_unconditional_link() {
    assert_eq!(
        marmalade_teammates("{event: marmalade}"),
        ["cond-dev", "free-dev"]
    );
}

#[test]
fn mut_85_a_ticket_keyword_link_that_the_query_does_not_hold_ranks_below_an_unconditional_link() {
    assert_eq!(
        marmalade_teammates("{ticket_keyword: quokka}"),
        ["free-dev", "cond-dev"]
    );
}

#[test]
fn mut_86_a_file_glob_link_gives_no_project_score_when_no_project_file_matches_it() {
    let f = Fixture::corpus();
    let mut request = SearchRequest::new("build the project");
    request.project = Some(ProjectFacts::from_names(["main.rs", "src"]));
    let response = f.search(&request);
    let godot = response
        .skills
        .iter()
        .find(|s| s.id == "godot-build")
        .unwrap();
    assert_eq!(godot.components.project, 0.0, "{godot:?}");
    assert!(
        !godot.reason.contains("project matches"),
        "{}",
        godot.reason
    );
}
