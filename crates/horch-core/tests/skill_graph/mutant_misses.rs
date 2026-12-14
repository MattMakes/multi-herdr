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
    assert!(
        (hit.score - hit.components.total()).abs() < 1e-9,
        "{hit:?}"
    );
}
