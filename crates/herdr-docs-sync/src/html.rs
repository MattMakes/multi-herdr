use anyhow::{anyhow, bail, Result};

const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

const RAW_TEXT_ELEMENTS: &[&str] = &["script", "style"];

const FOREIGN_ELEMENTS: &[&str] = &["svg", "math"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Text(String),
    Element(Element),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.attribute("class")
            .is_some_and(|classes| classes.split_whitespace().any(|c| c == class))
    }

    pub fn child_elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    pub fn find(&self, matches: &dyn Fn(&Element) -> bool) -> Option<&Element> {
        self.child_elements().find_map(|child| {
            if matches(child) {
                Some(child)
            } else {
                child.find(matches)
            }
        })
    }

    pub fn text(&self) -> String {
        self.children
            .iter()
            .map(|node| match node {
                Node::Text(text) => text.clone(),
                Node::Element(element) => element.text(),
            })
            .collect()
    }
}

pub fn parse(html: &str) -> Result<Element> {
    let mut scanner = Scanner::new(html);
    let mut tree = TreeBuilder::default();
    while let Some(token) = scanner.next_token()? {
        match token.kind {
            TokenKind::Text(text) => tree.text(text, token.start)?,
            TokenKind::CData(_) => bail!("unexpected CDATA section at byte {}", token.start),
            TokenKind::Close(name) => tree.close(&name.to_ascii_lowercase(), token.start)?,
            TokenKind::Open(tag) => {
                let name = tag.name.to_ascii_lowercase();
                let raw_text = RAW_TEXT_ELEMENTS.contains(&name.as_str());
                tree.open(name, &tag, token.start)?;
                if raw_text {
                    let text = scanner.raw_text(tag.name)?;
                    tree.append(Node::Text(text.to_string()));
                }
            }
        }
    }
    tree.finish()
}

#[derive(Default)]
struct TreeBuilder {
    root: Element,
    open: Vec<(Element, usize)>,
}

impl TreeBuilder {
    fn current(&mut self) -> &mut Element {
        self.open
            .last_mut()
            .map_or(&mut self.root, |(element, _)| element)
    }

    fn append(&mut self, node: Node) {
        self.current().children.push(node);
    }

    fn text(&mut self, text: &str, start: usize) -> Result<()> {
        let parent = self.current();
        let opens_pre = parent.name == "pre" && parent.children.is_empty();
        let shown = text
            .strip_prefix('\n')
            .filter(|_| opens_pre)
            .unwrap_or(text);
        let decoded = decode(shown, start + text.len() - shown.len(), Dialect::Html)?;
        self.append(Node::Text(decoded));
        Ok(())
    }

    fn open(&mut self, name: String, tag: &OpenTag<'_>, start: usize) -> Result<()> {
        let is_void = VOID_ELEMENTS.contains(&name.as_str());
        if tag.self_closing && !is_void && !self.is_foreign(&name) {
            bail!("<{name}/> at byte {start} cannot close itself");
        }
        let attributes = tag
            .attributes
            .iter()
            .map(|(key, value)| {
                Ok((
                    key.to_ascii_lowercase(),
                    decode(value, start, Dialect::Html)?,
                ))
            })
            .collect::<Result<_>>()?;
        let element = Element {
            name,
            attributes,
            children: Vec::new(),
        };
        if is_void || tag.self_closing {
            self.append(Node::Element(element));
        } else {
            self.open.push((element, start));
        }
        Ok(())
    }

    fn is_foreign(&self, name: &str) -> bool {
        FOREIGN_ELEMENTS.contains(&name)
            || self
                .open
                .iter()
                .any(|(element, _)| FOREIGN_ELEMENTS.contains(&element.name.as_str()))
    }

    fn close(&mut self, name: &str, start: usize) -> Result<()> {
        match self.open.pop() {
            Some((element, _)) if element.name == name => {
                self.append(Node::Element(element));
                Ok(())
            }
            Some((element, opened)) => bail!(
                "unexpected </{name}> at byte {start}: <{}> from byte {opened} is still open",
                element.name
            ),
            None => bail!("unexpected </{name}> at byte {start}: no element is open"),
        }
    }

    fn finish(self) -> Result<Element> {
        match self.open.last() {
            Some((element, start)) => {
                bail!("<{}> at byte {start} is never closed", element.name)
            }
            None => Ok(self.root),
        }
    }
}

pub struct Token<'a> {
    pub start: usize,
    pub kind: TokenKind<'a>,
}

pub enum TokenKind<'a> {
    Text(&'a str),
    CData(&'a str),
    Open(OpenTag<'a>),
    Close(&'a str),
}

pub struct OpenTag<'a> {
    pub name: &'a str,
    pub self_closing: bool,
    attributes: Vec<(&'a str, &'a str)>,
}

pub struct Scanner<'a> {
    source: &'a str,
    position: usize,
}

impl<'a> Scanner<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
        }
    }

    pub fn next_token(&mut self) -> Result<Option<Token<'a>>> {
        loop {
            let start = self.position;
            let kind = if self.rest().is_empty() {
                return Ok(None);
            } else if self.skip("<!--") {
                self.until("-->")?;
                continue;
            } else if self.skip("<![CDATA[") {
                TokenKind::CData(self.until("]]>")?)
            } else if self.skip("<?") {
                self.until("?>")?;
                continue;
            } else if self.skip("<!") {
                self.until(">")?;
                continue;
            } else if self.skip("</") {
                TokenKind::Close(self.until(">")?.trim_end())
            } else if self.skip("<") {
                TokenKind::Open(self.open_tag(start)?)
            } else {
                TokenKind::Text(self.take_while(|c| c != '<'))
            };
            return Ok(Some(Token { start, kind }));
        }
    }

    fn raw_text(&mut self, name: &str) -> Result<&'a str> {
        let end = self
            .rest()
            .find(&format!("</{name}"))
            .ok_or_else(|| anyhow!("<{name}> before byte {} is never closed", self.position))?;
        Ok(self.take(end))
    }

    fn open_tag(&mut self, start: usize) -> Result<OpenTag<'a>> {
        let name = self.name();
        if !name.starts_with(|c: char| c.is_alphabetic()) {
            bail!("unexpected < at byte {start}");
        }
        let mut attributes = Vec::new();
        loop {
            self.skip_whitespace();
            let self_closing = self.skip("/>");
            if self_closing || self.skip(">") {
                return Ok(OpenTag {
                    name,
                    self_closing,
                    attributes,
                });
            }
            attributes.push(self.attribute(name, start)?);
        }
    }

    fn attribute(&mut self, tag: &str, start: usize) -> Result<(&'a str, &'a str)> {
        let name = self.name();
        if name.is_empty() {
            bail!(
                "malformed <{tag}> tag from byte {start} at byte {}",
                self.position
            );
        }
        self.skip_whitespace();
        if !self.skip("=") {
            return Ok((name, ""));
        }
        self.skip_whitespace();
        let value = if self.skip("\"") {
            self.until("\"")?
        } else if self.skip("'") {
            self.until("'")?
        } else {
            self.take_while(|c| !c.is_ascii_whitespace() && c != '>')
        };
        Ok((name, value))
    }

    fn name(&mut self) -> &'a str {
        self.take_while(|c| !c.is_ascii_whitespace() && !"/>=<\"'".contains(c))
    }

    fn skip_whitespace(&mut self) {
        self.take_while(|c| c.is_ascii_whitespace());
    }

    fn rest(&self) -> &'a str {
        &self.source[self.position..]
    }

    fn take(&mut self, length: usize) -> &'a str {
        let taken = &self.rest()[..length];
        self.position += length;
        taken
    }

    fn take_while(&mut self, wanted: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        self.take(rest.find(|c| !wanted(c)).unwrap_or(rest.len()))
    }

    fn skip(&mut self, prefix: &str) -> bool {
        let found = self.rest().starts_with(prefix);
        if found {
            self.position += prefix.len();
        }
        found
    }

    fn until(&mut self, end: &str) -> Result<&'a str> {
        let length = self
            .rest()
            .find(end)
            .ok_or_else(|| anyhow!("no {end} after byte {}", self.position))?;
        let taken = self.take(length);
        self.position += end.len();
        Ok(taken)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Html,
    Xml,
}

pub fn decode(text: &str, start: usize, dialect: Dialect) -> Result<String> {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(ampersand) = rest.find('&') {
        let position = start + text.len() - rest.len() + ampersand;
        decoded.push_str(&rest[..ampersand]);
        rest = &rest[ampersand + 1..];
        if let Some(name) = reference_name(rest) {
            let character = resolve(name, dialect)
                .ok_or_else(|| anyhow!("unknown entity &{name}; at byte {position}"))?;
            decoded.push(character);
            rest = &rest[name.len() + 1..];
        } else if dialect == Dialect::Html {
            decoded.push('&');
        } else {
            bail!("unescaped & at byte {position}");
        }
    }
    decoded.push_str(rest);
    Ok(decoded)
}

fn reference_name(text: &str) -> Option<&str> {
    let end = text.find(|c: char| !c.is_ascii_alphanumeric() && c != '#')?;
    (end > 0 && text[end..].starts_with(';')).then_some(&text[..end])
}

fn resolve(name: &str, dialect: Dialect) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        return numeric_character(number);
    }
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ if dialect == Dialect::Html => html_character(name),
        _ => None,
    }
}

fn numeric_character(number: &str) -> Option<char> {
    let code = match number.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => number.parse(),
    };
    char::from_u32(code.ok()?).filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
}

fn html_character(name: &str) -> Option<char> {
    Some(match name {
        "nbsp" => '\u{a0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "middot" => '·',
        "bull" => '•',
        "times" => '×',
        "hellip" => '…',
        "ndash" => '\u{2013}',
        "mdash" => '\u{2014}',
        "lsquo" => '\u{2018}',
        "rsquo" => '\u{2019}',
        "ldquo" => '\u{201c}',
        "rdquo" => '\u{201d}',
        "laquo" => '«',
        "raquo" => '»',
        "larr" => '←',
        "uarr" => '↑',
        "rarr" => '→',
        "darr" => '↓',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(html: &str) -> Element {
        parse(html)
            .unwrap()
            .child_elements()
            .next()
            .unwrap()
            .clone()
    }

    fn error(html: &str) -> String {
        parse(html).unwrap_err().to_string()
    }

    #[test]
    fn builds_a_tree_of_elements_and_text() {
        let p = first("<!DOCTYPE html><P Class='lead big'>a <b>c</b><!-- no --> d</P>");
        assert_eq!(p.name, "p");
        assert!(p.has_class("big"));
        assert!(!p.has_class("bi"));
        assert_eq!(p.text(), "a c d");
        assert_eq!(p.child_elements().count(), 1);
    }

    #[test]
    fn reads_every_form_of_an_attribute() {
        let input =
            first(r#"<input disabled value=a/b title = "x > y" alt='"q"' href="?a=1&b=2&amp;c">"#);
        assert_eq!(input.attribute("disabled"), Some(""));
        assert_eq!(input.attribute("value"), Some("a/b"));
        assert_eq!(input.attribute("title"), Some("x > y"));
        assert_eq!(input.attribute("alt"), Some("\"q\""));
        assert_eq!(input.attribute("href"), Some("?a=1&b=2&c"));
        assert_eq!(input.attribute("absent"), None);
    }

    #[test]
    fn decodes_named_and_numeric_entities() {
        assert_eq!(
            first("<p>&lt;&#x3C;&#39;&nbsp;&middot; AT&T</p>").text(),
            "<<'\u{a0}· AT&T"
        );
        assert_eq!(error("<p>a &nope;</p>"), "unknown entity &nope; at byte 5");
        assert_eq!(
            error("<p>&#x110000;</p>"),
            "unknown entity &#x110000; at byte 3"
        );
    }

    #[test]
    fn void_and_foreign_elements_need_no_end_tag() {
        let p = first("<p>a<br>b<img src=x /><svg><path d='M0'/></svg></p>");
        let names: Vec<&str> = p.child_elements().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["br", "img", "svg"]);
        assert_eq!(p.text(), "ab");
        assert_eq!(
            error("<p><div/></p>"),
            "<div/> at byte 3 cannot close itself"
        );
    }

    #[test]
    fn script_and_style_hold_raw_text() {
        let script = first("<script>if (a < b && c) { '<p>' }</script>");
        assert_eq!(script.text(), "if (a < b && c) { '<p>' }");
        assert!(error("<style>a{}").contains("<style> before byte 7"));
    }

    #[test]
    fn a_newline_straight_after_pre_is_not_content() {
        assert_eq!(first("<pre>\n\na\n</pre>").text(), "\na\n");
    }

    #[test]
    fn an_unclosed_or_unexpected_tag_names_its_byte() {
        assert_eq!(
            error("<div><p>a</div>"),
            "unexpected </div> at byte 9: <p> from byte 5 is still open"
        );
        assert_eq!(
            error("a</p>"),
            "unexpected </p> at byte 1: no element is open"
        );
        assert_eq!(error("<div><p></p>"), "<div> at byte 0 is never closed");
        assert_eq!(error("<p>a < b</p>"), "unexpected < at byte 5");
        assert_eq!(error("<p"), "malformed <p> tag from byte 0 at byte 2");
        assert_eq!(error("<p id=\"a>"), "no \" after byte 7");
        assert_eq!(error("<!-- a"), "no --> after byte 4");
        assert_eq!(
            error("<p><![CDATA[a]]></p>"),
            "unexpected CDATA section at byte 3"
        );
    }

    #[test]
    fn find_returns_the_first_match_in_document_order() {
        let root = parse("<div><p id=a><i id=b></i></p></div><i id=c></i>").unwrap();
        let found = root.find(&|e| e.name == "i").unwrap();
        assert_eq!(found.attribute("id"), Some("b"));
        assert!(root.find(&|e| e.name == "b").is_none());
    }
}
