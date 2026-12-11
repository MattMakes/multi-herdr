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
