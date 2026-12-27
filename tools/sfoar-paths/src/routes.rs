use crate::{Result, ensure, path};
use roxmltree::{Document, ParsingOptions};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Eq, PartialEq)]
pub struct MatchKey {
    pub prefix: String,
    pub tag: String,
    pub suffix: String,
    pub events: usize,
}
impl MatchKey {
    pub fn identity(&self) -> String {
        format!("{}|{}|{}", self.prefix, self.tag, self.suffix)
    }
}
fn label(value: &str) -> Result<String> {
    ensure(
        value
            .bytes()
            .all(|c| c.is_ascii_graphic() && !b"|/\\".contains(&c)),
        "invalid tag component",
    )?;
    Ok(value.to_ascii_lowercase())
}
pub fn afx(data: &[u8], name: &str, frames: u16) -> Result<MatchKey> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: 4096,
        ..Default::default()
    };
    let doc = Document::parse_with_options(std::str::from_utf8(data)?, options)?;
    let root = doc.root_element();
    ensure(
        root.has_tag_name("root") && root.attributes().len() == 0,
        "AFX root",
    )?;
    let mut seen = BTreeSet::new();
    let mut tag = String::new();
    let mut prefix = String::new();
    let mut suffix = String::new();
    let mut events = 0usize;
    for n in root.children().filter(|n| n.is_element()) {
        let kind = n.tag_name().name();
        ensure(
            n.tag_name().namespace().is_none() && n.attributes().len() == 0 && seen.insert(kind),
            "duplicate or ambiguous AFX field",
        )?;
        if !matches!(kind, "events" | "flags") {
            ensure(!n.children().any(|q| q.is_element()), "nested AFX field")?;
        }
        let value = n.text().unwrap_or("");
        match kind {
            "tag" => tag = label(value)?,
            "prefix" => prefix = label(value)?,
            "suffix" => suffix = label(value)?,
            "filename" => ensure(
                Path::new(name)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case(value)),
                "AFX filename mismatch",
            )?,
            "is_state" => ensure(matches!(value, "0" | "1"), "bad state flag")?,
            "events" => {
                for event in n.children().filter(|q| q.is_element()) {
                    let fields: Vec<_> = event.children().filter(|q| q.is_element()).collect();
                    ensure(
                        event.has_tag_name("event")
                            && fields.len() == 3
                            && fields[0].has_tag_name("frame")
                            && fields[1].has_tag_name("name")
                            && fields[2].has_tag_name("payload"),
                        "event fields",
                    )?;
                    ensure(
                        fields[0].text().unwrap_or("").parse::<u16>()? < frames
                            && fields[1].text().is_some_and(|s| !s.is_empty()),
                        "invalid event name or frame",
                    )?;
                    events += 1;
                }
            }
            "flags" => ensure(
                n.children()
                    .filter(|q| q.is_element())
                    .all(|q| q.has_tag_name("flag")),
                "unknown AFX flags",
            )?,
            _ => return Err(format!("unrecognized AFX field {kind}").into()),
        }
    }
    ensure(
        seen.contains("is_state") && seen.contains("filename") && !tag.is_empty(),
        "incomplete AFX",
    )?;
    Ok(MatchKey {
        prefix,
        tag,
        suffix,
        events,
    })
}
pub fn signature(raw: &[u8]) -> Result<(u16, u16)> {
    ensure(
        raw.len() >= 64 && raw[40..42] == [5, 0],
        "expected standard AF v5 header at 40",
    )?;
    let bones = u16::from_le_bytes(raw[42..44].try_into()?);
    let frames = u16::from_le_bytes(raw[44..46].try_into()?);
    ensure(bones > 0 && frames > 0, "empty AF")?;
    Ok((bones, frames))
}
// Same normalized byte input as the stock registration convention. This is a
// name lookup key only. It supplies no integrity or identity guarantee.
fn key_crc(value: &str) -> u32 {
    let mut c = 0u32;
    for b in value.bytes() {
        c ^= b.to_ascii_lowercase() as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 {
                (c >> 1) ^ 0xedb88320
            } else {
                c >> 1
            };
        }
    }
    c
}
pub fn bucket(graph: &str, folders: &[&str]) -> u64 {
    u64::from(key_crc(&graph.replace('/', "\\")))
        | (u64::from(key_crc(&folders.join("|").replace('/', "\\"))) << 32)
}
pub fn list(data: &[u8], id: u64) -> Result<BTreeSet<String>> {
    let mut lines = std::str::from_utf8(data)?.lines();
    ensure(
        lines.next() == Some("3")
            && lines.next() == Some("1")
            && lines.next() == Some(&id.to_string()),
        "wrong registration header",
    )?;
    let count = lines.next().ok_or("no path count")?.parse::<usize>()?;
    ensure((1..=4096).contains(&count), "unsupported path count")?;
    let mut keys = BTreeSet::new();
    for raw in lines {
        let k = path(raw)?;
        ensure(
            k.starts_with("actors/") && k.ends_with(".af") && keys.insert(k),
            "bad or repeated AF path",
        )?;
    }
    ensure(keys.len() == count, "different file count")?;
    Ok(keys)
}
/// Match a complete native source path, a path relative to its known Animations
/// root, or an OAR-style pack/submod path anchored at that *same* root.
pub fn request(raw: &str, base: &str) -> Result<String> {
    let norm = path(raw)?;
    let (parent, _) = base
        .split_once("/animations/")
        .ok_or("missing Animations folder")?;
    let root = format!("{parent}/animations/");
    let trimmed = norm.strip_prefix("meshes/").unwrap_or(&norm);
    let relative = if let Some(rest) = trimmed.strip_prefix(&root) {
        if let Some(rest) = rest.strip_prefix("openanimationreplacer/") {
            rest.splitn(3, '/')
                .nth(2)
                .ok_or("OAR path must include pack/submod")?
        } else {
            rest
        }
    } else {
        ensure(
            !norm.starts_with("meshes/") && !norm.starts_with("actors/"),
            "foreign actor or perspective",
        )?;
        trimmed
    };
    let full = format!("{root}{relative}");
    ensure(
        full.starts_with(&format!("{base}/")) && full.ends_with(".af"),
        "outside the registered source folder",
    )?;
    Ok(full)
}
