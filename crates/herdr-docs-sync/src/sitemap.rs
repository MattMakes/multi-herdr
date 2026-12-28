use anyhow::{anyhow, bail, Result};
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesRef, Event};
use quick_xml::Reader;

pub const DOCS_PREFIX: &str = "https://herdr.dev/tui/docs/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sitemap {
    Index(Vec<String>),
    Urls(Vec<String>),
}

pub fn parse(xml: &str) -> Result<Sitemap> {
    let mut reader = Reader::from_str(xml);

    let mut scan = SitemapScan::default();
    let mut buf = Vec::new();

    while scan.event(next_event(&mut reader, &mut buf)?)? {
        buf.clear();
    }

    scan.finish()
}

fn next_event<'b>(reader: &mut Reader<&[u8]>, buf: &'b mut Vec<u8>) -> Result<Event<'b>> {
    reader.read_event_into(buf).map_err(|e| {
        anyhow!(
            "malformed sitemap XML at byte {}: {e}",
            reader.buffer_position()
        )
    })
}

#[derive(Default)]
struct SitemapScan {
    is_index: bool,
    in_loc: bool,
    location: String,
    depth: i32,
    locations: Vec<String>,
}

impl SitemapScan {
    fn event(&mut self, event: Event<'_>) -> Result<bool> {
        if !matches!(event, Event::Text(_) | Event::GeneralRef(_)) {
            self.finish_location();
        }
        match event {
            Event::Eof => return Ok(false),
            Event::Start(e) => self.start(e.name().as_ref()),
            Event::End(e) => self.end(e.name().as_ref()),
            Event::Text(text) if self.in_loc => self.location.push_str(&text),
            Event::GeneralRef(reference) if self.in_loc => {
                self.location.push_str(&resolve(&reference)?);
            }
            _ => {}
        }
        Ok(true)
    }

    fn start(&mut self, name: &str) {
        self.depth += 1;
        let name = local_name(name);
        self.is_index |= name == "sitemapindex";
        self.in_loc |= name == "loc";
    }

    fn end(&mut self, name: &str) {
        self.depth -= 1;
        self.in_loc &= local_name(name) != "loc";
    }

    fn finish_location(&mut self) {
        let text = std::mem::take(&mut self.location);
        let location = text.trim();
        if !location.is_empty() {
            self.locations.push(location.to_string());
        }
    }

    fn finish(self) -> Result<Sitemap> {
        if self.depth != 0 {
            bail!(
                "sitemap XML ended with {} element(s) still open; \
                 the download looks truncated",
                self.depth
            );
        }
        Ok(if self.is_index {
            Sitemap::Index(self.locations)
        } else {
            Sitemap::Urls(self.locations)
        })
    }
}

fn resolve(reference: &BytesRef<'_>) -> Result<String> {
    if let Some(character) = reference.resolve_char_ref()? {
        return Ok(character.to_string());
    }
    resolve_xml_entity(reference)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("unknown entity &{};", &**reference))
}

fn local_name(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DocPage {
    pub url: String,
    pub file_name: String,
    pub raw: bool,
}

pub fn doc_pages(urls: &[String]) -> Vec<DocPage> {
    let mut pages: Vec<DocPage> = urls
        .iter()
        .filter_map(|url| {
            let rest = url.strip_prefix(DOCS_PREFIX)?;
            let slug = rest.trim_end_matches('/');
            let file_name = if slug.is_empty() {
                "tui/README.md".to_string()
            } else if slug.contains('/') || !is_plain_slug(slug) {
                return None;
            } else {
                format!("tui/{slug}.md")
            };
            Some(DocPage {
                url: url.clone(),
                file_name,
                raw: false,
            })
        })
        .collect();
    pages.sort();
    pages.dedup_by(|a, b| a.file_name == b.file_name);
    pages
}

pub fn is_plain_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !slug.starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_sitemap_index() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
            <sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
              <sitemap><loc>https://herdr.dev/sitemap-0.xml</loc></sitemap>
            </sitemapindex>"#;
        assert_eq!(
            parse(xml).unwrap(),
            Sitemap::Index(vec!["https://herdr.dev/sitemap-0.xml".to_string()])
        );
    }

    #[test]
    fn ignores_xhtml_link_alternates() {
        let xml = r#"<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"
                             xmlns:xhtml="http://www.w3.org/1999/xhtml">
              <url>
                <loc>https://herdr.dev/tui/docs/install/</loc>
                <xhtml:link rel="alternate" hreflang="ja" href="https://herdr.dev/ja/tui/docs/install/"/>
                <xhtml:link rel="alternate" hreflang="zh-CN" href="https://herdr.dev/zh-cn/tui/docs/install/"/>
              </url>
            </urlset>"#;
        assert_eq!(
            parse(xml).unwrap(),
            Sitemap::Urls(vec!["https://herdr.dev/tui/docs/install/".to_string()])
        );
    }

    #[test]
    fn rejects_truncated_xml() {
        let err = parse("<urlset><url><loc>https://herdr.dev/tui/docs/install/</loc>")
            .unwrap_err()
            .to_string();
        assert!(err.contains("looks truncated"), "{err}");

        assert!(parse("<urlset><loc>unclosed").is_err());
        assert!(parse("<urlset></noturlset>").is_err(), "mismatched end tag");
    }

    #[test]
    fn collects_only_loc_text_and_trims_it() {
        let xml = "<urlset><url><loc> https://herdr.dev/tui/docs/a/ </loc>\
                   <lastmod>2026-01-01</lastmod></url></urlset>";
        assert_eq!(
            parse(xml).unwrap(),
            Sitemap::Urls(vec!["https://herdr.dev/tui/docs/a/".to_string()])
        );
    }

    #[test]
    fn a_location_with_references_is_1_url() {
        let xml = "<urlset><url><loc> https://herdr.dev/?a=1&amp;b=2&#38;c=x &lt; y </loc></url></urlset>";
        assert_eq!(
            parse(xml).unwrap(),
            Sitemap::Urls(vec!["https://herdr.dev/?a=1&b=2&c=x < y".to_string()])
        );
    }

    #[test]
    fn rejects_an_unknown_entity_in_a_location() {
        let xml = "<urlset><url><loc>https://herdr.dev/&nope;</loc></url></urlset>";
        let err = parse(xml).unwrap_err().to_string();
        assert!(err.contains("nope"), "{err}");
    }

    #[test]
    fn rejects_mismatched_tags_as_malformed() {
        let err = parse("<urlset><url></urlset>").unwrap_err().to_string();
        assert!(err.contains("malformed sitemap XML"), "{err}");
    }

    #[test]
    fn accepts_a_well_formed_but_empty_urlset() {
        assert_eq!(parse("<urlset></urlset>").unwrap(), Sitemap::Urls(vec![]));
    }

    #[test]
    fn maps_the_docs_index_to_readme() {
        let pages = doc_pages(&["https://herdr.dev/tui/docs/".to_string()]);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].file_name, "tui/README.md");
    }

    #[test]
    fn maps_slugs_to_markdown_files() {
        let urls: Vec<String> = [
            "https://herdr.dev/tui/docs/install/",
            "https://herdr.dev/tui/docs/cli-reference/",
            "https://herdr.dev/tui/docs/config-reference/",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let pages = doc_pages(&urls);
        let names: Vec<&str> = pages.iter().map(|p| p.file_name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "tui/cli-reference.md",
                "tui/config-reference.md",
                "tui/install.md"
            ]
        );
    }

    #[test]
    fn excludes_translations_and_non_docs_pages() {
        let urls: Vec<String> = [
            "https://herdr.dev/",
            "https://herdr.dev/blog/",
            "https://herdr.dev/blog/herdr-0-6-3/",
            "https://herdr.dev/compare/",
            "https://herdr.dev/ja/tui/docs/install/",
            "https://herdr.dev/zh-cn/tui/docs/install/",
            "https://herdr.dev/tui/docs/install/",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let pages = doc_pages(&urls);
        assert_eq!(pages.len(), 1, "{pages:#?}");
        assert_eq!(pages[0].url, "https://herdr.dev/tui/docs/install/");
    }

    #[test]
    fn skips_entries_that_are_not_clean_slugs() {
        let urls: Vec<String> = [
            "https://herdr.dev/tui/docs/\"/>",
            "https://herdr.dev/tui/docs/a/b/",
            "https://herdr.dev/tui/docs/../etc/",
            "https://herdr.dev/tui/docs/.hidden/",
            "https://herdr.dev/tui/docs/with space/",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert!(doc_pages(&urls).is_empty(), "{:#?}", doc_pages(&urls));
    }

    #[test]
    fn deduplicates_pages_that_map_to_the_same_file() {
        let urls: Vec<String> = [
            "https://herdr.dev/tui/docs/install/",
            "https://herdr.dev/tui/docs/install",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let pages = doc_pages(&urls);
        assert_eq!(pages.len(), 1, "{pages:#?}");
    }

    #[test]
    fn handles_the_live_sitemap_shape_end_to_end() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
          <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"
                  xmlns:xhtml="http://www.w3.org/1999/xhtml">
            <url><loc>https://herdr.dev/</loc></url>
            <url><loc>https://herdr.dev/tui/docs/</loc>
              <xhtml:link rel="alternate" hreflang="ja" href="https://herdr.dev/ja/tui/docs/"/></url>
            <url><loc>https://herdr.dev/tui/docs/agent-automation/</loc></url>
            <url><loc>https://herdr.dev/tui/docs/troubleshooting/</loc></url>
            <url><loc>https://herdr.dev/ja/tui/docs/install/</loc></url>
          </urlset>"#;
        let Sitemap::Urls(urls) = parse(xml).unwrap() else {
            panic!("expected a urlset");
        };
        let pages = doc_pages(&urls);
        let names: Vec<&str> = pages.iter().map(|p| p.file_name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "tui/README.md",
                "tui/agent-automation.md",
                "tui/troubleshooting.md"
            ]
        );
    }
}
