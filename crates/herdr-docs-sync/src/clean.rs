use std::fmt::Write as _;

use anyhow::{bail, Result};

use crate::html::{self, Element, Node};

const CONTENT_CLASS: &str = "sl-markdown-content";

const DROPPED_TAGS: &[&str] = &[
    "script",
    "style",
    "link",
    "noscript",
    "button",
    "svg",
    "template",
    "figcaption",
];

const DROPPED_CLASSES: &[&str] = &["sr-only", "sl-anchor-link", "copy"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanPage {
    pub title: Option<String>,
    pub content: Vec<Content>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(String),
    Element {
        name: String,
        attributes: Vec<(String, String)>,
        children: Vec<Content>,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    Table(String),
}

pub fn clean(html: &str) -> Result<CleanPage> {
    let document = html::parse(html)?;
    let Some(content) = document.find(&|e| e.has_class(CONTENT_CLASS)) else {
        bail!(
            "no .{CONTENT_CLASS} element in the page. The docs site layout may have \
             changed; the extraction selectors in clean.rs need updating."
        );
    };
    Ok(CleanPage {
        title: page_title(&document),
        content: simplify(&content.children),
    })
}

fn page_title(document: &Element) -> Option<String> {
    let heading = document.find(&|e| e.name == "h1")?;
    let text = heading.text().trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn simplify(nodes: &[Node]) -> Vec<Content> {
    let mut content = Vec::new();
    let mut follows_code = false;
    for node in nodes {
        match node {
            Node::Text(text) => push_text(text, &mut content),
            Node::Element(element) => {
                if follows_code && element.name == "code" {
                    push_text(" ", &mut content);
                }
                content.extend(simplify_element(element));
            }
        }
        follows_code = matches!(node, Node::Element(element) if element.name == "code");
    }
    content
}

fn push_text(text: &str, content: &mut Vec<Content>) {
    if let Some(Content::Text(previous)) = content.last_mut() {
        previous.push_str(text);
    } else {
        content.push(Content::Text(text.to_string()));
    }
}

fn simplify_element(element: &Element) -> Option<Content> {
    if is_dropped(element) {
        None
    } else if element.has_class("expressive-code") {
        element.find(&|e| e.name == "pre").map(code_block)
    } else if element.name == "pre" {
        Some(code_block(element))
    } else if element.name == "table" {
        Some(Content::Table(render_table(element)))
    } else {
        Some(Content::Element {
            name: element.name.clone(),
            attributes: element.attributes.clone(),
            children: simplify(&element.children),
        })
    }
}

fn is_dropped(element: &Element) -> bool {
    DROPPED_TAGS.contains(&element.name.as_str())
        || DROPPED_CLASSES.iter().any(|class| element.has_class(class))
}

fn code_block(pre: &Element) -> Content {
    let language = pre
        .attribute("data-language")
        .filter(|l| !l.is_empty() && *l != "plaintext")
        .map(str::to_string);

    let mut lines: Vec<String> = Vec::new();
    collect_code_lines(pre, &mut lines);
    let code = if lines.is_empty() {
        pre.text()
    } else {
        lines.join("\n")
    };
    Content::CodeBlock {
        language,
        code: code.trim_end_matches('\n').to_string(),
    }
}

fn collect_code_lines(element: &Element, lines: &mut Vec<String>) {
    for child in element.child_elements() {
        if child.has_class("ec-line") {
            lines.push(child.text());
        } else {
            collect_code_lines(child, lines);
        }
    }
}

fn render_table(table: &Element) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    collect_rows(table, &mut rows);
    rows.retain(|row| !row.is_empty());
    if rows.is_empty() {
        return String::new();
    }

    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let render_row = |cells: &Vec<String>| {
        let mut padded: Vec<&str> = cells.iter().map(String::as_str).collect();
        padded.resize(columns, "");
        format!("| {} |", padded.join(" | "))
    };

    let mut out = String::new();
    out.push_str(&render_row(&rows[0]));
    out.push('\n');
    let _ = write!(out, "| {} |", vec!["---"; columns].join(" | "));
    for row in &rows[1..] {
        out.push('\n');
        out.push_str(&render_row(row));
    }
    out
}

fn collect_rows(element: &Element, rows: &mut Vec<Vec<String>>) {
    for child in element.child_elements() {
        if child.name == "tr" {
            rows.push(
                child
                    .child_elements()
                    .filter(|cell| matches!(cell.name.as_str(), "td" | "th"))
                    .map(|cell| escape_cell(&inline_markdown(cell)))
                    .collect(),
            );
        } else {
            collect_rows(child, rows);
        }
    }
}

fn escape_cell(text: &str) -> String {
    text.replace('|', r"\|")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn inline_markdown(element: &Element) -> String {
    element
        .children
        .iter()
        .map(|child| match child {
            Node::Text(text) => text.clone(),
            Node::Element(element) => inline_element(element),
        })
        .collect()
}

fn inline_element(element: &Element) -> String {
    match element.name.as_str() {
        "code" | "kbd" | "samp" => format!("`{}`", element.text()),
        "strong" | "b" => format!("**{}**", inline_markdown(element)),
        "em" | "i" => format!("*{}*", inline_markdown(element)),
        "a" => link_markdown(element),
        "br" => " ".to_string(),
        _ if is_dropped(element) => String::new(),
        _ => inline_markdown(element),
    }
}

fn link_markdown(link: &Element) -> String {
    let label = inline_markdown(link);
    match link.attribute("href") {
        Some(href) => format!("[{label}]({href})"),
        None => label,
    }
}

#[cfg(test)]
fn tables(page: &CleanPage) -> Vec<&str> {
    page.content
        .iter()
        .filter_map(|content| match content {
            Content::Table(table) => Some(table.as_str()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::render;

    fn starlight_page(body: &str) -> String {
        format!(
            r#"<!DOCTYPE html><html><head><title>t</title>
               <style>.x{{color:red}}</style></head><body>
               <header><nav><a href="/docs/">Docs nav</a></nav></header>
               <div class="main-pane"><main>
                 <div class="content-panel"><div class="sl-container">
                   <h1 id="_top" class="astro-j6tvhyss">Install Herdr</h1>
                 </div></div>
                 <div class="content-panel"><div class="sl-container">
                   <div class="sl-markdown-content">{body}</div>
                 </div></div>
               </main></div>
               <footer>Footer</footer>
               <script>console.log(1)</script></body></html>"#
        )
    }

    fn rendered(body: &str) -> String {
        render(&clean(&starlight_page(body)).unwrap().content)
    }

    #[test]
    fn recovers_the_page_title_from_outside_the_content_element() {
        let page = clean(&starlight_page("<p>prose</p>")).unwrap();
        assert_eq!(page.title.as_deref(), Some("Install Herdr"));
        assert!(render(&page.content).contains("prose"));
    }

    #[test]
    fn strips_heading_anchor_links() {
        let content = rendered(
            r##"<div class="heading-wrapper"><h2 id="install">Install</h2>
               <a class="sl-anchor-link" href="#install">
                 <span class="sl-anchor-icon"><svg><path d="M0 0"></path></svg></span>
                 <span class="sr-only">Section titled &#8220;Install&#8221;</span>
               </a></div>"##,
        );
        assert!(content.contains("Install"));
        assert!(!content.contains("Section titled"), "{content}");
        assert!(!content.contains("svg"), "{content}");
        assert!(!content.contains("sl-anchor"), "{content}");
    }

    #[test]
    fn rebuilds_expressive_code_blocks() {
        let content = rendered(
            r#"<div class="expressive-code">
                 <link rel="stylesheet" href="/_astro/ec.css">
                 <script type="module" src="/_astro/ec.js"></script>
                 <figure class="frame is-terminal not-content">
                   <figcaption class="header"><span class="title"></span>
                     <span class="sr-only">Terminal window</span></figcaption>
                   <pre data-language="bash"><code><div class="ec-line"><div class="code"><span style="--0:#82AAFF">curl</span><span style="--0:#D6DEEB"> </span><span style="--0:#82AAFF">-fsSL</span><span> https://herdr.dev/install.sh</span></div></div><div class="ec-line"><div class="code"><span>echo done</span></div></div></code></pre>
                   <div class="copy"><button data-code="curl">x</button></div>
                 </figure>
               </div>"#,
        );

        assert!(content.contains("```bash\n"), "{content}");
        assert!(
            content.contains("curl -fsSL https://herdr.dev/install.sh"),
            "{content}"
        );
        assert!(content.contains("echo done"), "{content}");
        assert!(!content.contains("Terminal window"), "{content}");
        assert!(!content.contains("button"), "{content}");
        assert!(!content.contains("stylesheet"), "{content}");
        assert!(!content.contains("span"), "{content}");
    }

    #[test]
    fn code_lines_are_preserved_exactly() {
        let content = rendered(
            r#"<div class="expressive-code"><figure><pre data-language="toml"><code><div class="ec-line"><div class="code"><span>  [ui]</span></div></div><div class="ec-line"><div class="code"></div></div><div class="ec-line"><div class="code"><span>tab_bar_position = </span><span>"bottom"</span></div></div></code></pre></figure></div>"#,
        );
        assert!(
            content.contains("  [ui]\n\ntab_bar_position = \"bottom\""),
            "{content}"
        );
    }

    #[test]
    fn plain_pre_blocks_pass_through() {
        let content = rendered("<pre><code>plain text\nsecond</code></pre>");
        assert!(content.contains("plain text\nsecond"), "{content}");
    }

    #[test]
    fn drops_page_chrome_outside_the_content_element() {
        let content = rendered("<p>only this</p>");
        for noise in ["Docs nav", "Footer", "console.log", "color:red"] {
            assert!(!content.contains(noise), "{noise} in {content}");
        }
    }

    #[test]
    fn keeps_link_and_image_targets() {
        let content = rendered(
            r#"<p><a href="/docs/quick-start/">Quick start</a>
               <img src="/_astro/logo.svg" alt="Herdr"></p>"#,
        );
        assert!(content.contains("](/docs/quick-start/)"), "{content}");
        assert!(content.contains("](/_astro/logo.svg)"), "{content}");
        assert!(content.contains("![Herdr]"), "{content}");
    }

    #[test]
    fn escapes_text_that_would_otherwise_be_markup() {
        let content = rendered("<p>use &lt;pane-id&gt; &amp; go</p>");
        assert!(content.contains(r"\<pane-id> \& go"), "{content}");
    }

    #[test]
    fn a_missing_content_element_is_an_error_that_says_why() {
        let err = clean("<html><body><main><p>redesigned</p></main></body></html>")
            .unwrap_err()
            .to_string();
        assert!(err.contains("sl-markdown-content"), "{err}");
        assert!(err.contains("clean.rs"), "{err}");
    }

    #[test]
    fn a_page_without_an_h1_still_converts() {
        let html = r#"<html><body><div class="sl-markdown-content"><p>x</p></div></body></html>"#;
        let page = clean(html).unwrap();
        assert_eq!(page.title, None);
        assert!(render(&page.content).contains('x'));
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;
    use crate::page::render;

    fn table_page(table: &str) -> String {
        format!(
            r#"<html><body><h1>T</h1>
               <div class="sl-markdown-content">{table}</div></body></html>"#
        )
    }

    #[test]
    fn renders_a_pipe_table_with_inline_code() {
        let page = clean(&table_page(
            r#"<table><thead><tr><th>Source</th><th>Meaning</th></tr></thead>
               <tbody>
                 <tr><td><code dir="auto">visible</code></td>
                     <td>Current rendered screen.</td></tr>
                 <tr><td><code dir="auto">recent-unwrapped</code></td>
                     <td>Recent scrollback. Best for logs.</td></tr>
               </tbody></table>"#,
        ))
        .unwrap();

        assert_eq!(tables(&page).len(), 1);
        assert_eq!(
            tables(&page)[0],
            "| Source | Meaning |\n\
             | --- | --- |\n\
             | `visible` | Current rendered screen. |\n\
             | `recent-unwrapped` | Recent scrollback. Best for logs. |"
        );
        assert!(render(&page.content).contains(tables(&page)[0]));
        assert!(!render(&page.content).contains("<table"));
    }

    #[test]
    fn several_tables_keep_their_places() {
        let page = clean(&table_page(
            "<table><tr><td>a</td></tr></table><p>between</p><table><tr><td>b</td></tr></table>",
        ))
        .unwrap();
        assert_eq!(tables(&page).len(), 2);
        assert!(tables(&page)[0].contains('a'));
        assert!(tables(&page)[1].contains('b'));
        assert_eq!(
            render(&page.content).trim(),
            "| a |\n| --- |\n\nbetween\n\n| b |\n| --- |"
        );
    }

    #[test]
    fn a_table_without_a_head_uses_its_first_row() {
        let page = clean(&table_page(
            "<table><tr><td>Key</td><td>Value</td></tr><tr><td>a</td><td>1</td></tr></table>",
        ))
        .unwrap();
        assert_eq!(
            tables(&page)[0],
            "| Key | Value |\n| --- | --- |\n| a | 1 |"
        );
    }

    #[test]
    fn pipes_in_cells_are_escaped() {
        let page = clean(&table_page(
            "<table><tr><th>Cmd</th></tr><tr><td><code>a | b</code></td></tr></table>",
        ))
        .unwrap();
        assert!(
            tables(&page)[0].contains(r"`a \| b`"),
            "{}",
            tables(&page)[0]
        );
    }

    #[test]
    fn multiline_cell_content_is_flattened() {
        let page = clean(&table_page(
            "<table><tr><th>H</th></tr><tr><td>first\n   second\n\nthird</td></tr></table>",
        ))
        .unwrap();
        assert!(
            tables(&page)[0].contains("| first second third |"),
            "{}",
            tables(&page)[0]
        );
    }

    #[test]
    fn ragged_rows_are_padded_to_the_widest() {
        let page = clean(&table_page(
            "<table><tr><th>a</th><th>b</th><th>c</th></tr><tr><td>1</td></tr></table>",
        ))
        .unwrap();
        assert_eq!(
            tables(&page)[0],
            "| a | b | c |\n| --- | --- | --- |\n| 1 |  |  |"
        );
    }

    #[test]
    fn cell_links_and_emphasis_convert() {
        let page = clean(&table_page(
            r#"<table><tr><th>H</th></tr>
               <tr><td><a href="/docs/x/">See x</a> and <strong>bold</strong> and <em>it</em></td></tr>
               </table>"#,
        ))
        .unwrap();
        let table = tables(&page)[0];
        assert!(table.contains("[See x](/docs/x/)"), "{table}");
        assert!(table.contains("**bold**"), "{table}");
        assert!(table.contains("*it*"), "{table}");
    }

    #[test]
    fn cell_edge_elements_convert() {
        let page = clean(&table_page(
            r#"<table><tr><th>H</th></tr>
               <tr><td><a>plain</a> a<br>b <kbd>Ctrl</kbd> <span>wrapped</span><svg>icon</svg></td></tr>
               </table>"#,
        ))
        .unwrap();
        assert_eq!(
            tables(&page)[0],
            "| H |\n| --- |\n| plain a b `Ctrl` wrapped |"
        );
    }

    #[test]
    fn code_block_without_a_pre_is_dropped_and_the_first_pre_wins() {
        let page = clean(&table_page(
            r#"<div class="expressive-code"><p>no pre</p></div>
               <div class="expressive-code"><pre data-language="sh"><code>one</code></pre>
               <pre data-language="py"><code>two</code></pre></div>"#,
        ))
        .unwrap();
        let content = render(&page.content);
        assert!(!content.contains("no pre"), "{content}");
        assert!(content.contains("```sh\none\n```"), "{content}");
        assert!(!content.contains("two"), "{content}");
    }
}
