fn lexer_sample<'a>(input: &'a str) -> Vec<Vec<u8>> {
    let plain = "a \"quoted\" } brace";
    let raw = r#"raw "with" quotes { and } braces"#;
    let ch = '}';
    let escaped = '\'';
    // a line comment with fn hidden() { }
    /* a block /* nested */ comment with { */
    let byte = b'x';
    let nested: Vec<Vec<u8>> = Vec::new();
    nested
}
