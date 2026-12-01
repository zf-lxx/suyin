use quick_xml::events::Event;
use quick_xml::Reader;

use crate::util::{split_publisher, strip_html, truncate_chars};

#[derive(Debug, Clone)]
pub struct RawEntry {
    pub title: String,
    pub url: String,
    pub summary: String,
    pub published: Option<i64>,
    pub publisher: Option<String>,
}

pub fn parse_feed(xml: &str, limit: usize) -> Result<Vec<RawEntry>, String> {
    parse_feed_inner(xml, limit.max(1))
}

fn parse_feed_inner(xml: &str, limit: usize) -> Result<Vec<RawEntry>, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut out = Vec::new();
    let mut in_entry = false;
    let mut field = Field::Skip;
    let mut cur = Cur::default();

    loop {
        let event = match reader.read_event() {
            Ok(event) => event,
            Err(err) => {
                if out.is_empty() {
                    return Err(format!("XML 解析失败: {err}"));
                }
                break;
            }
        };
        match event {
            Event::Start(element) => {
                let qname = element.name();
                let name = local(qname.as_ref());
                if name == b"item" || name == b"entry" {
                    in_entry = true;
                    field = Field::Skip;
                    cur = Cur::default();
                    continue;
                }
                if !in_entry {
                    continue;
                }
                if name == b"link" {
                    if let Some(href) = attr(&element, b"href") {
                        let rel = attr(&element, b"rel").unwrap_or_default();
                        if cur.url.is_empty() || rel == "alternate" {
                            if rel.is_empty() || rel == "alternate" {
                                cur.url = href;
                            }
                        }
                    }
                }
                field = match name {
                    b"title" => Field::Title,
                    b"link" => Field::Link,
                    b"guid" | b"id" => Field::Guid,
                    b"description" | b"summary" => Field::Summary,
                    b"pubDate" | b"published" | b"updated" | b"date" => Field::Published,
                    b"source" => Field::Source,
                    _ => Field::Skip,
                };
            }
            Event::Empty(element) => {
                let qname = element.name();
                let name = local(qname.as_ref());
                if in_entry && name == b"link" {
                    if let Some(href) = attr(&element, b"href") {
                        let rel = attr(&element, b"rel").unwrap_or_default();
                        if rel.is_empty() || rel == "alternate" || cur.url.is_empty() {
                            if rel != "self" {
                                cur.url = href;
                            }
                        }
                    }
                }
                if name == b"item" || name == b"entry" {
                    // empty item, ignore
                }
            }
            Event::Text(text) => {
                if let Ok(value) = text.unescape() {
                    push_field(&mut cur, field, &value);
                }
            }
            Event::CData(text) => {
                push_field(&mut cur, field, &String::from_utf8_lossy(text.as_ref()));
            }
            Event::End(element) => {
                let qname = element.name();
                let name = local(qname.as_ref());
                if name == b"item" || name == b"entry" {
                    if let Some(entry) = finish(&cur) {
                        out.push(entry);
                    }
                    in_entry = false;
                    field = Field::Skip;
                    if out.len() >= limit {
                        break;
                    }
                } else if in_entry {
                    field = Field::Skip;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if out.is_empty() {
        let head = xml.chars().take(240).collect::<String>().to_lowercase();
        if !head.contains("<rss") && !head.contains("<feed") && !xml.contains("<item") && !xml.contains("<entry")
        {
            return Err("响应不是 RSS/Atom".into());
        }
    }
    Ok(out)
}

#[derive(Clone, Copy)]
enum Field {
    Skip,
    Title,
    Link,
    Guid,
    Summary,
    Published,
    Source,
}

#[derive(Default)]
struct Cur {
    title: String,
    url: String,
    guid: String,
    summary: String,
    published: String,
    source: String,
}

fn push_field(cur: &mut Cur, field: Field, value: &str) {
    let slot = match field {
        Field::Title => &mut cur.title,
        Field::Link => &mut cur.url,
        Field::Guid => &mut cur.guid,
        Field::Summary => &mut cur.summary,
        Field::Published => &mut cur.published,
        Field::Source => &mut cur.source,
        Field::Skip => return,
    };
    if slot.len() > 4_000 {
        return;
    }
    slot.push_str(value.trim());
}

fn finish(cur: &Cur) -> Option<RawEntry> {
    let (title, publisher_from_title) = split_publisher(&cur.title);
    if title.is_empty() {
        return None;
    }
    let mut url = cur.url.trim().to_string();
    if !url.starts_with("http") {
        let guid = cur.guid.trim();
        if guid.starts_with("http") {
            url = guid.to_string();
        }
    }
    if !url.starts_with("http") {
        return None;
    }
    let publisher = {
        let source = cur.source.trim();
        if !source.is_empty() {
            Some(source.to_string())
        } else {
            publisher_from_title
        }
    };
    Some(RawEntry {
        title,
        url,
        summary: truncate_chars(&strip_html(&cur.summary), 240),
        published: parse_time(cur.published.trim()),
        publisher,
    })
}

fn parse_time(value: &str) -> Option<i64> {
    if value.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(value) {
        return Some(dt.timestamp());
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(dt.timestamp());
    }
    let trimmed = value.trim_end_matches(" GMT").trim_end_matches(" UT");
    chrono::DateTime::parse_from_rfc3339(trimmed)
        .ok()
        .map(|dt| dt.timestamp())
}

fn local(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|byte| *byte == b':') {
        Some(index) => &name[index + 1..],
        None => name,
    }
}

fn attr(element: &quick_xml::events::BytesStart<'_>, key: &[u8]) -> Option<String> {
    for attribute in element.attributes().flatten() {
        if local(attribute.key.as_ref()) == key {
            let value = attribute
                .unescape_value()
                .ok()?
                .into_owned();
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rss_and_atom() {
        let rss = r#"<?xml version="1.0"?>
        <rss version="2.0"><channel>
          <item>
            <title><![CDATA[Oil jumps on Hormuz attacks - Reuters]]></title>
            <link>https://example.com/oil</link>
            <pubDate>Tue, 01 Dec 2026 12:00:00 GMT</pubDate>
            <description><![CDATA[<p>Crude rose $1.</p>]]></description>
          </item>
        </channel></rss>"#;
        let items = parse_feed(rss, 10).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Oil jumps on Hormuz attacks");
        assert_eq!(items[0].publisher.as_deref(), Some("Reuters"));
        assert_eq!(items[0].summary, "Crude rose $1.");
        assert!(items[0].published.is_some());

        let atom = r#"<?xml version="1.0"?>
        <feed xmlns="http://www.w3.org/2005/Atom">
          <entry>
            <title>Fed holds the line</title>
            <link rel="alternate" href="https://example.com/fed"/>
            <updated>2026-12-01T12:00:00Z</updated>
            <summary>Rates unchanged.</summary>
          </entry>
        </feed>"#;
        let items = parse_feed(atom, 10).unwrap();
        assert_eq!(items[0].url, "https://example.com/fed");
        assert_eq!(items[0].title, "Fed holds the line");
    }
}
