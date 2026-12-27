//! Offline auditor for a self-contained two-folder Starfield motion set.
//! Checks a declared mapping, never interprets an ESM or mutates pack contents.
mod archive;
mod routes;
use archive::Archive;
use routes::{afx, bucket, list, request, signature};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn ensure(ok: bool, why: &str) -> Result<()> {
    if !ok {
        return Err(why.to_owned().into());
    }
    Ok(())
}
fn path(raw: &str) -> Result<String> {
    ensure(
        !raw.is_empty()
            && raw.len() <= 512
            && raw
                .bytes()
                .all(|b| (0x20..0x7f).contains(&b) && !b":|\"*?<>".contains(&b)),
        "invalid game path",
    )?;
    let key = raw.replace('\\', "/").to_ascii_lowercase();
    ensure(
        key.split('/')
            .all(|p| !p.is_empty() && p.trim() == p && !p.ends_with('.')),
        "ambiguous or escaping path",
    )?;
    Ok(key)
}
const USAGE: &str = "sfoar-paths 'Pack - Main.ba2' --graph PATH.agx --base FOLDER --overlay FOLDER --allow BASE_RELATIVE_PATH.af ... [--request PATH.af] [--table]";
struct Pack {
    archive: PathBuf,
    graph: String,
    base: String,
    child: String,
    allow: BTreeSet<String>,
    query: Option<String>,
    table: bool,
}
impl Pack {
    fn args() -> Result<Self> {
        let mut args = std::env::args().skip(1);
        let archive = PathBuf::from(args.next().ok_or(USAGE)?);
        let mut graph = None;
        let mut parent = None;
        let mut overlay = None;
        let mut query = None;
        let mut allow = vec![];
        let mut table = false;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--table" if !table => table = true,
                "--graph" if graph.is_none() => graph = Some(path(&args.next().ok_or(USAGE)?)?),
                "--base" if parent.is_none() => parent = Some(path(&args.next().ok_or(USAGE)?)?),
                "--overlay" if overlay.is_none() => {
                    overlay = Some(path(&args.next().ok_or(USAGE)?)?)
                }
                "--allow" => allow.push(args.next().ok_or(USAGE)?),
                "--request" if query.is_none() => query = Some(args.next().ok_or(USAGE)?),
                _ => return Err(USAGE.into()),
            }
        }
        let (graph, base, child) = (
            graph.ok_or(USAGE)?,
            parent.ok_or(USAGE)?,
            overlay.ok_or(USAGE)?,
        );
        ensure(
            graph.starts_with("animtextdata/tables/graphs/")
                && graph.ends_with(".agx")
                && base.starts_with("actors/")
                && base.contains("/animations/")
                && base.rsplit_once('/').map(|q| q.0) == child.rsplit_once('/').map(|q| q.0)
                && base != child,
            "expected a graph and distinct sibling animation folders",
        )?;
        ensure(
            !allow.is_empty() && allow.len() <= 4096,
            "declare changes with --allow",
        )?;
        let mut keys = BTreeSet::new();
        for raw in allow {
            ensure(
                keys.insert(request(&raw, &base)?),
                "duplicate allowed change",
            )?;
        }
        let query = query.map(|v| request(&v, &base)).transpose()?;
        Ok(Self {
            archive,
            graph,
            base,
            child,
            allow: keys,
            query,
            table,
        })
    }
}
const AF: usize = 16 * 1024 * 1024;
const XML: usize = 1024 * 1024;
fn sets(pack: &Pack, ar: &mut Archive, first: u64, second: u64) -> Result<BTreeSet<String>> {
    let set = |dir: &str, id| format!("meshes/animtextdata/{dir}/{id}.txt");
    let before = list(&ar.get(&set("animationfiledata", first), XML)?, first)?;
    let after = list(&ar.get(&set("animationfiledata", second), XML)?, second)?;
    ensure(
        pack.allow.is_subset(&before),
        "allowlist contains an unregistered original",
    )?;
    ensure(
        before
            .iter()
            .all(|name| name.starts_with(&format!("{}/", pack.base))),
        "parent has an unrelated folder",
    )?;
    let wanted = before
        .iter()
        .map(|entry| resolve(pack, entry))
        .collect::<BTreeSet<_>>();
    ensure(
        wanted == after,
        "overlay paths differ from declared changes or omit an inherited entry",
    )?;
    let needed: BTreeSet<_> = before
        .union(&after)
        .flat_map(|k| [format!("meshes/{k}"), format!("meshes/{k}x")])
        .collect();
    let relevant = [
        format!("meshes/{}/", pack.base),
        format!("meshes/{}/", pack.child),
    ];
    for k in ar.names() {
        if relevant.iter().any(|s| k.starts_with(s)) && (k.ends_with(".afx") || k.ends_with(".af"))
        {
            ensure(needed.contains(k), "orphan file under declared folder")?;
        }
    }
    for (kind, magic) in [
        ("animationoffsets", &b"V5\n"[..]),
        ("dynamicidledata", &b"Version 1\n"[..]),
        (
            "animationstancedata",
            &b"5AnimationTransformedBoneArray_AnimationBoneTransform\0"[..],
        ),
    ] {
        let a = ar.get(&set(kind, first), AF)?;
        let b = ar.get(&set(kind, second), AF)?;
        ensure(
            a.starts_with(magic) && b.starts_with(magic),
            "table version or shape",
        )?;
    }
    Ok(before)
}
fn resolve(pack: &Pack, source: &str) -> String {
    if pack.allow.contains(source) {
        format!("{}{}", pack.child, &source[pack.base.len()..])
    } else {
        source.to_string()
    }
}
fn run(pack: Pack) -> Result<()> {
    let mut ar = Archive::open(&pack.archive)?;
    let first = bucket(&pack.graph, &[&pack.base]);
    let second = bucket(&pack.graph, &[&pack.child, &pack.base]);
    ensure(first != second, "overlapping set ids")?;
    let entries = sets(&pack, &mut ar, first, second)?;
    if let Some(q) = &pack.query {
        ensure(entries.contains(q), "request has no registered source path")?;
    }
    let mut keys = BTreeSet::new();
    let mut reports = Vec::new();
    let mut bones = None;
    let mut events = 0;
    let mut changes = BTreeMap::new();
    let mut all = BTreeMap::<Vec<u8>, Vec<&str>>::new();
    for from in &entries {
        let to = resolve(&pack, from);
        let raw = ar.get(&format!("meshes/{from}"), AF)?;
        let (span, frames) = signature(&raw)?;
        ensure(
            *bones.get_or_insert(span) == span,
            "different AF skeleton spans",
        )?;
        let xml = ar.get(&format!("meshes/{from}x"), XML)?;
        let key = afx(&xml, from, frames)?;
        ensure(keys.insert(key.identity()), "ambiguous prefix/tag/suffix")?;
        events += key.events;
        let action = if *from == to {
            "keep"
        } else {
            let new = ar.get(&format!("meshes/{to}"), AF)?;
            ensure(
                signature(&new)? == (span, frames),
                "AF frame count or span changed",
            )?;
            ensure(raw[..40] == new[..40], "AF preamble differs")?;
            ensure(new != raw, "declared replacement is identical")?;
            let sidecar = ar.get(&format!("meshes/{to}x"), XML)?;
            ensure(
                afx(&sidecar, &to, frames)? == key,
                "AFX key or event count changed",
            )?;
            ensure(sidecar == xml, "AFX sidecar bytes changed")?;
            changes.insert(to.clone(), new);
            "replace"
        };
        if pack.table
            || pack.query.as_ref() == Some(from)
            || action == "replace" && pack.query.is_none()
        {
            reports.push(format!(
                "{action}\t{}\t{frames}\t{}\tmeshes/{from}\tmeshes/{to}",
                key.identity(),
                key.events
            ));
        }
        all.entry(raw).or_default().push(from.as_str());
    }
    println!("source={first} overlay={second} graph={}", pack.graph);
    println!("action\tprefix|tag|suffix\tframes\tevents\tsource\tselected");
    for row in reports {
        println!("{row}");
    }
    for (dest, bytes) in &changes {
        for prior in all.get(bytes).into_iter().flatten() {
            println!("alias\t{dest}\t{prior}");
        }
    }
    println!(
        "PASS {} keys, {} replacements, {} inherited, {} events. Declared tables and paths only.",
        keys.len(),
        changes.len(),
        keys.len() - changes.len(),
        events
    );
    Ok(())
}
fn main() {
    if matches!(std::env::args().nth(1).as_deref(), Some("-h" | "--help")) {
        println!("{USAGE}");
        return;
    }
    if let Err(msg) = Pack::args().and_then(run) {
        eprintln!("sfoar-paths: {msg}");
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const GRAPH: &str = "animtextdata/tables/graphs/example.agx";
    const BASE: &str = "actors/worker/animations/base";
    const CHILD: &str = "actors/worker/animations/alternate";
    #[test]
    fn registration_order_matters() {
        assert_ne!(bucket(GRAPH, &[BASE]), bucket(GRAPH, &[CHILD, BASE]));

        assert_ne!(bucket(GRAPH, &[BASE, CHILD]), bucket(GRAPH, &[CHILD, BASE]));
    }
    #[test]
    fn normalized_request_and_anchored_pack() {
        let expected = format!("{BASE}/idle.af");
        for name in [
            r"base\Idle.af",
            r"Actors\Worker\Animations\base\Idle.af",
            "meshes/actors/worker/animations/OpenAnimationReplacer/Suite 2/Sub/base/Idle.af",
        ] {
            assert_eq!(request(name, BASE).unwrap(), expected);
        }
        for name in [
            r"C:\actors\idle.af",
            "/base/idle.af",
            "base//idle.af",
            "base/../idle.af",
            "base/idle.af.",
            "base/idle.hkx",
            "base2/idle.af",
            "idle.af",
            "actors/worker/_1stperson/animations/base/idle.af",
            "actors/worker/animations/openanimationreplacer/pack/base/idle.af",
            "actors/human/animations/base/idle.af",
            "meshes/actors/worker/animations/alternate/idle.af",
        ] {
            assert!(request(name, BASE).is_err(), "{name}");
        }
    }
    #[test]
    fn repeated_path_and_set_mismatch() {
        let good = b"3\r\n1\r\n42\r\n1\r\nActors\\x.af\r\n";
        assert_eq!(list(good, 42).unwrap().len(), 1);
        assert!(list(good, 43).is_err());
        assert!(list(b"3\n1\n42\n2\nActors/x.af\nactors/X.af\n", 42).is_err());
    }
    #[test]
    fn sidecar_limits() {
        let base = "<root><is_state>1</is_state><tag>idle</tag><filename>Idle.af</filename></root>";
        assert_eq!(
            afx(base.as_bytes(), "actors/idle.af", 1)
                .unwrap()
                .identity(),
            "|idle|"
        );
        for field in [
            "<tag>different</tag>",
            "<tag/>",
            "<bad/>",
            "<prefix>one|two</prefix>",
            "<events><event><frame>1</frame><name>event</name><payload/></event></events>",
        ] {
            let input = base.replace("</root>", &format!("{field}</root>"));
            assert!(
                afx(input.as_bytes(), "actors/idle.af", 1).is_err(),
                "{input}"
            );
        }
        assert!(afx(base.as_bytes(), "actors/ready_idle.af", 1).is_err());
    }
}
