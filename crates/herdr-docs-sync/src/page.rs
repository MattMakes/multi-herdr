use anyhow::Result;

use crate::clean::{self, Content};

const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "dd",
    "details",
    "dialog",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "section",
    "summary",
    "ul",
];

const BULLET: &str = "-   ";

pub fn to_markdown(html: &str) -> Result<String> {
    let page = clean::clean(html)?;
    let mut markdown = String::new();
    if let Some(title) = &page.title {
        markdown.push_str(&format!("# {title}\n\n"));
    }
    markdown.push_str(render(&page.content).trim_matches('\n'));
    Ok(normalize(&markdown))
}

pub fn render(content: &[Content]) -> String {
    render_children(content, "div")
}

fn render_children(children: &[Content], parent: &str) -> String {
    let mut out = String::new();
    let mut starts_line = BLOCK_TAGS.contains(&parent);
    for child in children {
        let is_block = is_block(child);
        if is_block {
            out.truncate(out.trim_end_matches(' ').len());
        }
        let length_before = out.len();
        match child {
            Content::Text(text) => push_text(text, starts_line, &mut out),
            Content::Element {
                name,
                attributes,
                children,
            } => push_joined(
                &render_element(name, attributes, children, parent),
                &mut out,
            ),
            Content::CodeBlock { language, code } => {
                push_joined(&code_block(language.as_deref(), code), &mut out);
            }
            Content::Table(table) => push_joined(&frame(table), &mut out),
        }
        if out.len() > length_before {
            starts_line = is_block || out.ends_with('\n');
        }
    }
    out
}

fn is_block(content: &Content) -> bool {
    match content {
        Content::Text(_) => false,
        Content::Element { name, .. } => BLOCK_TAGS.contains(&name.as_str()),
        Content::CodeBlock { .. } | Content::Table(_) => true,
    }
}

fn push_text(text: &str, starts_line: bool, out: &mut String) {
    let mut text = collapse_whitespace(text);
    if starts_line || out.ends_with(' ') {
        text = text.trim_start_matches(' ').to_string();
    }
    out.push_str(&escape_text(&text));
}

fn collapse_whitespace(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    for character in text.chars() {
        if !character.is_ascii_whitespace() {
            collapsed.push(character);
        } else if !collapsed.ends_with(' ') {
            collapsed.push(' ');
        }
    }
    collapsed
}

fn push_joined(content: &str, out: &mut String) {
    let newlines_before = out.len() - out.trim_end_matches('\n').len();
    let newlines_after = content.len() - content.trim_start_matches('\n').len();
    let surplus = (newlines_before + newlines_after).saturating_sub(2);
    let mut joined = &content[surplus.min(newlines_after)..];
    if out.ends_with(' ') {
        joined = joined.strip_prefix(' ').unwrap_or(joined);
    }
    if joined.starts_with('[') && out.ends_with('!') {
        out.insert(out.len() - 1, '\\');
    }
    out.push_str(joined);
}

fn frame(block: &str) -> String {
    format!("\n\n{}\n\n", block.trim_matches('\n'))
}

fn render_element(
    name: &str,
    attributes: &[(String, String)],
    children: &[Content],
    parent: &str,
) -> String {
    let inner = || render_children(children, name);
    match name {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => heading(name, inner().trim_ascii()),
        "ul" | "ol" => list(name, attributes, children, parent),
        "li" => list_item(BULLET, children),
        "blockquote" => quote(&inner()),
        "hr" => "\n\n* * *\n\n".to_string(),
        "br" => "\n".to_string(),
        "strong" | "b" => emphasis("**", &inner()),
        "em" | "i" => emphasis("*", &inner()),
        "code" => code_span(&plain_text(children)),
        "a" => link(attributes, inner()),
        "img" => image(attributes),
        _ if BLOCK_TAGS.contains(&name) => frame(&inner()),
        _ => inner().trim_matches('\n').to_string(),
    }
}

fn heading(name: &str, content: &str) -> String {
    let level = usize::from(name.as_bytes()[1] - b'0');
    let text = content.trim_end_matches('#');
    let closing = &content[text.len()..];
    let escape = if !closing.is_empty() && (text.is_empty() || text.ends_with(' ')) {
        "\\"
    } else {
        ""
    };
    frame(format!("{} {text}{escape}{closing}", "#".repeat(level)).trim_end())
}

fn list(name: &str, attributes: &[(String, String)], children: &[Content], parent: &str) -> String {
    let items = if name == "ol" {
        ordered_items(attributes, children)
    } else {
        render_children(children, name)
    };
    let items = items.trim_matches('\n');
    if parent == "li" {
        format!("\n{items}\n")
    } else {
        frame(items)
    }
}

fn ordered_items(attributes: &[(String, String)], children: &[Content]) -> String {
    let first: usize = attribute(attributes, "start")
        .and_then(|start| start.parse().ok())
        .unwrap_or(1);
    let items: Vec<&[Content]> = children.iter().filter_map(list_item_children).collect();
    let widest = (first + items.len()).saturating_sub(1).to_string().len();
    let mut out = String::new();
    for (index, item) in items.into_iter().enumerate() {
        let number = (first + index).to_string();
        let spaces = (2 + widest - number.len()).min(4);
        let marker = format!("{number}.{}", " ".repeat(spaces));
        push_joined(&list_item(&marker, item), &mut out);
    }
    out
}

fn list_item_children(content: &Content) -> Option<&[Content]> {
    match content {
        Content::Element { name, children, .. } if name == "li" => Some(children),
        _ => None,
    }
}

fn list_item(marker: &str, children: &[Content]) -> String {
    let content = render_children(children, "li");
    let indent = " ".repeat(marker.len());
    let mut out = format!("\n{marker}");
    for (index, line) in content.trim_ascii_start().lines().enumerate() {
        if index > 0 {
            out.push('\n');
            if !line.trim().is_empty() {
                out.push_str(&indent);
            }
        }
        out.push_str(line);
    }
    out
}

fn quote(content: &str) -> String {
    let lines: Vec<String> = content
        .trim_ascii()
        .lines()
        .map(|line| format!("> {line}"))
        .collect();
    frame(&lines.join("\n"))
}

fn emphasis(marker: &str, content: &str) -> String {
    let text = content.trim();
    if text.is_empty() {
        return content.to_string();
    }
    let (before, rest) = content.split_at(content.len() - content.trim_start().len());
    let after = &rest[text.len()..];
    format!("{before}{marker}{text}{marker}{after}")
}

fn code_block(language: Option<&str>, code: &str) -> String {
    let fence = "`".repeat(3.max(longest_backtick_run(code) + 1));
    frame(&format!(
        "{fence}{}\n{code}\n{fence}",
        language.unwrap_or_default()
    ))
}

fn longest_backtick_run(code: &str) -> usize {
    code.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

fn code_span(code: &str) -> String {
    let code = code.trim_ascii().replace('\n', " ");
    if code.is_empty() {
        return code;
    }
    let runs: Vec<usize> = code.split(|c| c != '`').map(str::len).collect();
    let mut length = 1;
    while runs.contains(&length) {
        length += 1;
    }
    let fence = "`".repeat(length);
    if code.starts_with('`') || code.ends_with('`') {
        format!("{fence} {code} {fence}")
    } else {
        format!("{fence}{code}{fence}")
    }
}

fn plain_text(content: &[Content]) -> String {
    content
        .iter()
        .map(|node| match node {
            Content::Text(text) => text.clone(),
            Content::Element { children, .. } => plain_text(children),
            Content::CodeBlock { code, .. } => code.clone(),
            Content::Table(table) => table.clone(),
        })
        .collect()
}

fn link(attributes: &[(String, String)], label: String) -> String {
    match attribute(attributes, "href") {
        Some(href) => format!(
            "[{}]({}{})",
            label.replace('\n', "&#10;"),
            link_destination(href),
            link_title(attributes)
        ),
        None => label,
    }
}

fn image(attributes: &[(String, String)]) -> String {
    let Some(source) = attribute(attributes, "src") else {
        return String::new();
    };
    let description = attribute(attributes, "alt").unwrap_or_default();
    format!(
        "![{}]({}{})",
        escape_inline(description, None),
        link_destination(source),
        link_title(attributes)
    )
}

fn attribute<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn link_destination(destination: &str) -> String {
    let escaped = backslash_escape(destination, r"\&()");
    if destination.is_empty() || destination.contains(' ') {
        format!("<{escaped}>")
    } else {
        escaped
    }
}

fn link_title(attributes: &[(String, String)]) -> String {
    attribute(attributes, "title").map_or(String::new(), |title| {
        format!(" \"{}\"", backslash_escape(title, "\"\\&"))
    })
}

fn backslash_escape(text: &str, special: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if special.contains(character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn escape_text(text: &str) -> String {
    escape_inline(text, block_marker(text))
}

fn block_marker(text: &str) -> Option<usize> {
    let run_end = |run: &str| text.find(|c| !run.contains(c)).unwrap_or(text.len());
    let ends_marker = |end: usize| text[end..].is_empty() || text[end..].starts_with(' ');
    match text.chars().next()? {
        '=' | '>' => Some(0),
        '-' if text.starts_with("- ") || run_end("- ") == text.len() => Some(0),
        '+' if ends_marker(1) => Some(0),
        '#' if ends_marker(run_end("#")) => Some(0),
        '0'..='9' => {
            let delimiter = run_end("0123456789");
            (text[delimiter..].starts_with(['.', ')']) && ends_marker(delimiter + 1))
                .then_some(delimiter)
        }
        _ => None,
    }
}

fn escape_inline(text: &str, marker: Option<usize>) -> String {
    let mut escaped = String::with_capacity(text.len());
    for (index, character) in text.char_indices() {
        let is_special = match character {
            '\\' | '&' | '*' | '_' | '`' | '[' | ']' | '$' => true,
            '<' => opens_html(&text[index + 1..]),
            '~' => delimits_strikethrough_or_fence(text, index),
            _ => marker == Some(index),
        };
        if is_special {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn opens_html(rest: &str) -> bool {
    let name = rest.strip_prefix('/').unwrap_or(rest);
    name.is_empty()
        || rest.starts_with(['!', '?'])
        || name.starts_with(|c: char| c.is_ascii_alphabetic())
}

fn delimits_strikethrough_or_fence(text: &str, index: usize) -> bool {
    let start = text[..index].trim_end_matches('~').len();
    let run = text[start..].len() - text[start..].trim_start_matches('~').len();
    start == 0 || run < 3
}

fn normalize(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len() + 1);
    let mut blank_run = 0;
    let mut in_fence = false;

    for line in markdown.lines() {
        if let Some(kept) = keep_line(line, &mut in_fence, &mut blank_run, out.is_empty()) {
            out.push_str(kept);
            out.push('\n');
        }
    }

    while out.ends_with("\n\n") {
        out.pop();
    }
    if out.is_empty() {
        out.push('\n');
    }
    out
}

fn keep_line<'a>(
    line: &'a str,
    in_fence: &mut bool,
    blank_run: &mut usize,
    out_empty: bool,
) -> Option<&'a str> {
    let trimmed = line.trim_end();
    if trimmed.trim_start().starts_with("```") {
        *in_fence = !*in_fence;
        *blank_run = 0;
        Some(trimmed)
    } else if *in_fence {
        Some(trimmed)
    } else if trimmed.is_empty() {
        *blank_run += 1;
        (*blank_run <= 1 && !out_empty).then_some(trimmed)
    } else {
        *blank_run = 0;
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(body: &str) -> String {
        format!(
            r#"<!DOCTYPE html><html><head><title>Docs</title>
               <style>.x{{color:red}}</style></head><body>
               <header><nav>Nav link</nav></header>
               <main>
                 <div class="content-panel"><h1>Install Herdr</h1></div>
                 <div class="sl-markdown-content">{body}</div>
               </main>
               <footer>Footer text</footer></body></html>"#
        )
    }

    #[test]
    fn output_starts_with_the_page_title_as_an_h1() {
        let md = to_markdown(&page("<p>Some prose.</p>")).unwrap();
        assert!(md.starts_with("# Install Herdr\n\n"), "{md}");
        assert!(md.contains("Some prose."));
        assert!(!md.contains("Nav link"), "{md}");
        assert!(!md.contains("Footer text"), "{md}");
    }

    #[test]
    fn code_blocks_keep_their_language_and_shape() {
        let md = to_markdown(&page(
            r#"<div class="expressive-code"><figure class="frame">
                 <figcaption><span class="sr-only">Terminal window</span></figcaption>
                 <pre data-language="bash"><code><div class="ec-line"><div class="code"><span>brew</span><span> install herdr</span></div></div></code></pre>
                 <div class="copy"><button data-code="brew install herdr">c</button></div>
               </figure></div>"#,
        ))
        .unwrap();

        assert!(md.contains("```bash"), "{md}");
        assert!(md.contains("brew install herdr"), "{md}");
        assert!(!md.contains("Terminal window"), "{md}");
        assert_eq!(
            md.matches("```").count(),
            2,
            "exactly one fenced block:\n{md}"
        );
    }

    #[test]
    fn heading_anchors_do_not_leak_into_the_text() {
        let md = to_markdown(&page(
            r##"<div class="heading-wrapper"><h2 id="install">Install</h2>
               <a class="sl-anchor-link" href="#install">
                 <span class="sr-only">Section titled &#8220;Install&#8221;</span></a></div>"##,
        ))
        .unwrap();
        assert!(md.contains("## Install"), "{md}");
        assert!(!md.contains("Section titled"), "{md}");
        assert!(!md.contains("(#install)"), "{md}");
    }

    #[test]
    fn converts_links_and_inline_code() {
        let md = to_markdown(&page(
            r#"<p>See <a href="/docs/quick-start/">Quick start</a> and
               <code>herdr pane split</code>.</p>"#,
        ))
        .unwrap();
        assert!(md.contains("[Quick start](/docs/quick-start/)"), "{md}");
        assert!(md.contains("`herdr pane split`"), "{md}");
    }

    #[test]
    fn neighbouring_code_elements_stay_separate_code_spans() {
        let md = to_markdown(&page(
            "<p><code>auto</code><code>login</code><code>non_login</code></p>",
        ))
        .unwrap();
        assert!(md.contains("`auto` `login` `non_login`"), "{md}");
    }

    #[test]
    fn uses_dash_bullets() {
        let md = to_markdown(&page("<ul><li>one</li><li>two</li></ul>")).unwrap();
        let markers: Vec<char> = md
            .lines()
            .skip_while(|l| !l.trim_start().starts_with(['-', '*']))
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.trim_start().chars().next().unwrap())
            .collect();
        assert_eq!(markers, vec!['-', '-'], "{md}");
    }

    #[test]
    fn preserves_tables() {
        let md = to_markdown(&page(
            r#"<table><thead><tr><th>Flag</th><th>Meaning</th></tr></thead>
               <tbody><tr><td><code>--no-focus</code></td><td>Do not focus</td></tr></tbody></table>"#,
        ))
        .unwrap();
        assert!(md.contains("--no-focus"), "{md}");
        assert!(md.contains("Meaning"), "{md}");
    }

    fn body_markdown(body: &str) -> String {
        let markdown = to_markdown(&page(body)).unwrap();
        markdown
            .strip_prefix("# Install Herdr\n\n")
            .unwrap()
            .to_string()
    }

    #[test]
    fn converts_the_cards_of_the_docs_index() {
        let md = body_markdown(
            r##"<div class="card-grid"> <article class="card sl-flex"> <p class="title sl-flex">  <span class="astro-v5tidmuc">Coming from tmux or zellij?</span> </p> <div class="body"><p>You already know the model. The prefix is <code dir="auto">ctrl+b</code>.</p><p><a href="/tui/docs/concepts/">Concepts →</a> · <a href="/tui/docs/configuration/#keybindings">Keybindings →</a></p></div> </article> </div>
<div class="sl-heading-wrapper level-h2"><h2 id="intro">Or let your agent introduce you</h2><a class="sl-anchor-link" href="#intro"><span aria-hidden="true" class="sl-anchor-icon"><svg width="16"><path fill="currentcolor" d="m12"/></svg></span><span class="sr-only">Section titled “Or let your agent introduce you”</span></a></div>"##,
        );
        assert_eq!(
            md,
            "Coming from tmux or zellij?\n\n\
             You already know the model. The prefix is `ctrl+b`.\n\n\
             [Concepts →](/tui/docs/concepts/) · [Keybindings →](/tui/docs/configuration/#keybindings)\n\n\
             ## Or let your agent introduce you\n"
        );
    }

    #[test]
    fn converts_the_entries_of_the_config_reference() {
        let md = body_markdown(
            r#"<div class="filter"> <input type="search" placeholder="filter keys"> <p class="meta">2 keys</p> </div> <section class="config-reference-section"> <h2 id="ref-general">General</h2> <ul class="config-reference-list"> <li class="row" data-search="onboarding"> <div class="head"> <code class="key">onboarding</code> <span class="type">boolean</span> <span class="default">
default <code>unset</code> </span> </div> <p class="desc"> Writes onboarding = false.  </p> </li><li class="row"> <div class="head"> <code class="key">server.name</code> <span class="type">string</span> </div> <p class="desc"> A name. </p> </li> </ul> </section>"#,
        );
        assert_eq!(
            md,
            "2 keys\n\n\
             ## General\n\n\
             -   `onboarding` boolean default `unset`\n\n    \
             Writes onboarding = false.\n\n\
             -   `server.name` string\n\n    \
             A name.\n"
        );
    }

    #[test]
    fn converts_the_numbered_steps_of_the_session_page() {
        let md = body_markdown(
            r#"<ol>
<li>Find the directory with <code dir="auto">herdr session list --json</code>.</li>
<li>Stop that server (<code dir="auto">herdr session stop &#x3C;name></code> for a named session).</li>
</ol>
<p>Snapshots contain layout, not processes.</p>
<div class="expressive-code"><figure class="frame"><figcaption class="header"></figcaption><pre data-language="toml"><code><div class="ec-line"><div class="code"><span>[session]</span></div></div><div class="ec-line"><div class="code"><span class="indent">  </span><span>resume = true</span></div></div></code></pre></figure></div>
<table><thead><tr><th>Key</th><th>Result</th></tr></thead><tbody><tr><td><code dir="auto">resume</code></td><td>Restores <em>agents</em></td></tr></tbody></table>"#,
        );
        assert_eq!(
            md,
            "1.  Find the directory with `herdr session list --json`.\n\
             2.  Stop that server (`herdr session stop <name>` for a named session).\n\n\
             Snapshots contain layout, not processes.\n\n\
             ```toml\n[session]\n  resume = true\n```\n\n\
             | Key | Result |\n| --- | --- |\n| `resume` | Restores *agents* |\n"
        );
    }

    #[test]
    fn nested_blocks_are_indented_below_their_list_marker() {
        let md = body_markdown(
            "<ul><li>a<ul><li>b</li></ul></li><li><p>c</p><pre>x\n\ny</pre></li></ul>\
             <blockquote><p>q</p><p>r</p></blockquote>",
        );
        assert_eq!(
            md,
            "-   a\n    -   b\n-   c\n\n    ```\n    x\n\n    y\n    ```\n\n> q\n>\n> r\n"
        );
    }

    #[test]
    fn ordered_lists_start_at_their_number_and_align() {
        assert_eq!(
            body_markdown(r#"<ol start="9"><li>a</li><li>b</li></ol>"#),
            "9.   a\n10.  b\n"
        );
    }

    #[test]
    fn text_that_reads_as_a_block_marker_is_escaped() {
        for (text, expected) in [
            ("1. x", r"1\. x"),
            ("1.5", "1.5"),
            ("- x", r"\- x"),
            ("---", r"\---"),
            ("--flag", "--flag"),
            ("+ x", r"\+ x"),
            ("# x", r"\# x"),
            ("#tag", "#tag"),
            ("= x", r"\= x"),
            ("&gt; x", r"\> x"),
        ] {
            assert_eq!(
                body_markdown(&format!("<p>{text}</p>")),
                format!("{expected}\n")
            );
        }
    }

    #[test]
    fn text_that_reads_as_inline_markup_is_escaped() {
        for (text, expected) in [
            (r"a_b*c`d[e]$f\g", r"a\_b\*c\`d\[e\]\$f\\g"),
            ("a &lt;b&gt; &lt; 3 &lt;/c", r"a \<b> < 3 \</c"),
            ("a ~b~ ~~~c", r"a \~b\~ ~~~c"),
            ("wow!<a href=\"/x\">y</a>", r"wow\![y](/x)"),
        ] {
            assert_eq!(
                body_markdown(&format!("<p>{text}</p>")),
                format!("{expected}\n")
            );
        }
    }

    #[test]
    fn a_heading_keeps_its_last_number_sign() {
        assert_eq!(body_markdown("<h2>Bind #</h2>"), "## Bind \\#\n");
        assert_eq!(body_markdown("<h3>Learn C#</h3>"), "### Learn C#\n");
    }

    #[test]
    fn code_with_backticks_gets_a_longer_fence() {
        assert_eq!(
            body_markdown("<p><code>a`b</code> or <code>`c`</code></p>"),
            "``a`b`` or `` `c` ``\n"
        );
        assert_eq!(
            body_markdown("<pre>a ```` b</pre>"),
            "`````\na ```` b\n`````\n"
        );
    }

    #[test]
    fn emphasis_images_and_link_titles_convert() {
        assert_eq!(
            body_markdown(
                r#"<p>a<strong> b </strong>c <em>d</em><i> </i><br>
                   <img src="/a (1).svg" alt="x_y"> <a href="/a(1)" title='say "z"'>l</a></p><hr>"#
            ),
            "a **b** c *d*\n![x\\_y](</a \\(1\\).svg>) [l](/a\\(1\\) \"say \\\"z\\\"\")\n\n* * *\n"
        );
    }

    #[test]
    fn malformed_markup_fails_the_page() {
        let err = to_markdown(&page("<p>a</div>")).unwrap_err().to_string();
        assert!(err.contains("unexpected </div> at byte"), "{err}");
    }

    #[test]
    fn output_ends_with_exactly_one_newline() {
        let md = to_markdown(&page("<p>a</p>")).unwrap();
        assert!(md.ends_with('\n'));
        assert!(!md.ends_with("\n\n"));
    }

    #[test]
    fn normalize_collapses_blank_runs_and_trailing_space() {
        assert_eq!(normalize("a   \n\n\n\nb\n\n\n"), "a\n\nb\n");
        assert_eq!(normalize("\n\n\na\n"), "a\n");
        assert_eq!(normalize(""), "\n");
        assert_eq!(normalize("   \n"), "\n");
    }

    #[test]
    fn normalize_leaves_blank_lines_inside_code_fences() {
        let input = "text\n\n```toml\n[ui]\n\n\nkey = 1\n```\n\n\nafter\n";
        assert_eq!(
            normalize(input),
            "text\n\n```toml\n[ui]\n\n\nkey = 1\n```\n\nafter\n"
        );
    }

    #[test]
    fn normalize_handles_indented_and_unterminated_fences() {
        assert_eq!(
            normalize("  ```sh   \nx  \n\n\ny\n  ```\n\n\nz\n"),
            "  ```sh\nx\n\n\ny\n  ```\n\nz\n"
        );
        assert_eq!(normalize("```\na\n\n\n\nb\n"), "```\na\n\n\n\nb\n");
    }

    #[test]
    fn normalize_keeps_one_blank_line_straight_after_a_fence() {
        assert_eq!(normalize("```\na\n```\n\nb\n"), "```\na\n```\n\nb\n");
    }
}
