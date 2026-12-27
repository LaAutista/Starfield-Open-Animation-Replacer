//! Linux author tool. The game DLL links the same sfoar-rules crate.
mod esm;

use sfoar_rules::{MAX_CONFIG, MAX_RULES, Rule, Snapshot, Truth, select, sfoar_validate};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
type Error = Box<dyn std::error::Error>;
type Result<T> = std::result::Result<T, Error>;
type Registry = BTreeMap<u32, esm::Form>;

static FORMS: OnceLock<Registry> = OnceLock::new();
fn check(ok: bool, why: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(why.to_string().into())
    }
}

fn file(path: &Path) -> Result<File> {
    let meta = path.symlink_metadata()?;
    check(meta.file_type().is_file(), "expected an ordinary file")?;
    Ok(File::open(path)?)
}
fn directory(path: &Path) -> Result<()> {
    if !path.symlink_metadata()?.file_type().is_dir() {
        return Err(format!("{} is not an ordinary folder", path.display()).into());
    }
    Ok(())
}
fn component(dir: &Path, name: &str) -> Result<Option<PathBuf>> {
    directory(dir)?;
    let mut path = None;
    for e in fs::read_dir(dir)? {
        let e = e?;
        if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            check(path.is_none(), "case-colliding names")?;
            path = Some(e.path());
        }
    }
    Ok(path)
}
fn read_rules(
    dir: &Path,
    depth: usize,
    seen: &mut usize,
    rules: &mut BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    directory(dir)?;
    for entry in fs::read_dir(dir)? {
        let e = entry?;
        *seen += 1;
        check(*seen <= 4096, "more than 4096 pack entries")?;
        let ty = e.file_type()?;
        let path = e.path();
        check(
            ty.is_dir() || ty.is_file(),
            "linked or irregular pack entry",
        )?;
        if ty.is_dir() {
            if depth < 2 {
                read_rules(&path, depth + 1, seen, rules)?;
            }
            continue;
        }
        if !e
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case("config.json")
        {
            continue;
        }
        check(depth == 2, "config.json must be under pack/submod")?;
        let parent = path.parent().ok_or("missing submod")?;
        let leaf = |p: &Path| {
            p.file_name()
                .and_then(|s| s.to_str())
                .map(str::to_ascii_lowercase)
                .ok_or("invalid folder name")
        };
        let key = format!(
            "{}/{}",
            leaf(parent.parent().ok_or("missing mod")?)?,
            leaf(parent)?
        );
        let mut bytes = Vec::new();
        file(&path)?
            .take(MAX_CONFIG as u64 + 1)
            .read_to_end(&mut bytes)?;
        check(
            !bytes.is_empty() && bytes.len() <= MAX_CONFIG,
            "empty or oversized config",
        )?;
        check(
            rules.len() < MAX_RULES && rules.insert(key, bytes).is_none(),
            "duplicate submod or rule limit",
        )?;
    }
    Ok(())
}
fn lookup_name(name: &[u8]) -> String {
    String::from_utf8_lossy(name).to_ascii_lowercase()
}

fn parse(name: &str, data: &[u8], resolve: impl FnMut(&[u8], u32) -> Option<u32>) -> Result<Rule> {
    Rule::parse(data, resolve).map_err(|(reason, offset)| {
        let prefix = &data[..offset.min(data.len())];
        let line = prefix.iter().filter(|&&c| c == b'\n').count() + 1;
        format!(
            "{name}/config.json line {line} byte {offset}: {reason:?} (code {})",
            reason as u32
        )
        .into()
    })
}

extern "win64" fn valid(id: u32, role: u32) -> u32 {
    let Some(form) = FORMS.get().and_then(|table| table.get(&id)) else {
        return 0;
    };
    let expected = match role {
        1 => b"FLST",
        2 => b"KYWD",
        3 => b"ACHR",
        4 => b"NPC_",
        5 => b"RACE",
        6 => b"WEAP",
        _ => return 0,
    };
    u32::from(*expected == form.tag && (role != 3 || form.flags & 0x400 != 0))
}

fn membership(r: &Rule, names: &BTreeMap<String, u32>, records: &Registry) -> Result<()> {
    let list = records
        .get(&r.group)
        .and_then(|f| f.members.as_ref())
        .ok_or("missing route list")?;
    check(!list.is_empty(), "empty route list")?;
    let mut matched = false;
    for (owner, local) in list {
        if let Some(prefix) = names.get(owner) {
            let id = *prefix | *local;
            check(
                records.get(&id).is_some_and(|row| row.tag == *b"KYWD"),
                "route list contains a non-keyword",
            )?;
            matched |= id == r.keyword;
        } else {
            return Err(format!("route list requires {owner}").into());
        }
    }
    check(
        r.keyword == 0 || matched,
        "selected keyword is not in this FLST",
    )
}

fn load_masters(
    roots: &[PathBuf],
    mut wanted: BTreeMap<String, BTreeSet<u32>>,
) -> Result<(BTreeMap<String, u32>, Registry)> {
    let mut prefixes = BTreeMap::new();
    let mut forms = Registry::new();
    let mut next = 1u32;
    for pass in 0..2 {
        let mut additional = BTreeMap::<String, BTreeSet<u32>>::new();
        for (name, ids) in &wanted {
            check(
                name.ends_with(".esm")
                    && Path::new(name).file_name().and_then(|x| x.to_str()) == Some(name),
                "author checker requires bare full .esm names",
            )?;
            let prefix = if let Some(&index) = prefixes.get(name) {
                index
            } else if name == "starfield.esm" {
                0
            } else {
                check(next < 0xfd, "full slot limit")?;
                next += 1;
                (next - 1) << 24
            };
            let mut path = None;
            for root in roots {
                if let Some(p) = component(root, name)? {
                    if path.is_some() {
                        return Err(format!("multiple providers for {name}").into());
                    }
                    path = Some(p);
                }
            }
            let path = path.ok_or_else(|| format!("missing full master {name}"))?;
            let found = esm::read(&path, name, ids).map_err(|why| format!("{name}: {why}"))?;
            for (local, record) in found {
                if pass == 0
                    && let Some(members) = &record.members
                {
                    for (owner, key) in members {
                        if !wanted.get(owner).is_some_and(|ids| ids.contains(key)) {
                            additional.entry(owner.clone()).or_default().insert(*key);
                        }
                    }
                }
                forms.insert(prefix | local, record);
            }
            prefixes.insert(name.clone(), prefix);
        }
        wanted = additional;
        if wanted.is_empty() {
            break;
        }
    }
    Ok((prefixes, forms))
}

fn evaluate_sample(table: &[Rule], paths: &[String], sample: &str) -> Result<()> {
    let raw = sample
        .split(',')
        .map(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let [
        actor,
        base,
        race,
        group,
        view,
        weapon,
        flags,
        level,
        magazine,
    ] = raw[..]
    else {
        return Err("use nine hexadecimal values for --sample".into());
    };
    let c = Snapshot {
        actor,
        base,
        race,
        group,
        view,
        weapon,
        flags,
        level,
        magazine,
    };
    for (path, rule) in paths.iter().zip(table) {
        let state = match rule.evaluate(&c) {
            Truth::Yes => "match",
            Truth::No => "skip",
            Truth::Unknown => "unknown",
        };
        println!("{state:8} {path}");
    }
    println!("Selected {0:08X}", select(table, &c));
    Ok(())
}

const USAGE: &str = "sfoar-check DATA [--include DATA] [--sample actor,base,race,group,view,weapon,flags,level,magazine]";
fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(first) = args.next() else {
        return Err(USAGE.into());
    };
    if matches!(first.as_str(), "-h" | "--help") {
        println!("{USAGE}");
        return Ok(());
    }
    let mut roots = vec![PathBuf::from(first)];
    let mut samples = Vec::new();
    while let Some(opt) = args.next() {
        match opt.as_str() {
            "--include" => roots.push(args.next().ok_or("missing extra folder")?.into()),
            "--sample" => samples.push(args.next().ok_or("missing sample")?),
            _ => return Err(format!("unexpected argument {opt}").into()),
        }
    }
    let mut dir = roots[0].clone();
    for part in ["SFSE", "Plugins", "SFOAR"] {
        dir = component(&dir, part)?.ok_or_else(|| format!("{} missing {part}", dir.display()))?;
    }
    let mut packs = BTreeMap::new();
    read_rules(&dir, 0, &mut 0, &mut packs)?;
    check(!packs.is_empty(), "no pack/submod/config.json found")?;
    let mut wanted = BTreeMap::<String, BTreeSet<u32>>::new();
    let mut ordinal = 0u32;
    for (name, bytes) in &packs {
        let mut ids = BTreeMap::new();
        parse(name, bytes, |plugin, local| {
            let key = lookup_name(plugin);
            wanted.entry(key.clone()).or_default().insert(local);
            // Keep alias identity during the inventory pass. No selection here.
            Some(*ids.entry((key, local)).or_insert_with(|| {
                ordinal += 1;
                ordinal
            }))
        })?;
    }
    let (names, forms) = load_masters(&roots, wanted)?;
    println!("Synthetic full slots for this check only");
    for (name, index) in &names {
        println!("{:02X} {name}", index >> 24);
    }
    let _ = FORMS.set(forms);
    let catalog = FORMS.get().ok_or("no catalog")?;
    let mut table = Vec::new();
    let mut paths = Vec::new();
    let mut ties = BTreeSet::new();
    for (name, bytes) in &packs {
        let rule = parse(name, bytes, |plugin, id| {
            names.get(&lookup_name(plugin)).map(|&slot| slot | id)
        })?;
        // SAFETY: immutable Rule from the same crate, process-lifetime checked catalog,
        // non-allocating callback with the matching Win64 calling convention.
        if unsafe { sfoar_validate(&rule, Some(valid)) } != 1 {
            return Err(
                format!("{name}: wrong form type or non-persistent actor reference").into(),
            );
        }
        membership(&rule, &names, catalog).map_err(|e| format!("{name}: {e}"))?;
        if rule.disabled == 0 && !ties.insert((rule.group, rule.view, rule.priority)) {
            eprintln!("warning: {name} has a priority tie, first sorted match wins");
        }
        println!(
            "{name} priority={} group={:08X} view={} route={:08X}{}",
            rule.priority,
            rule.group,
            rule.view,
            rule.keyword,
            if rule.disabled == 0 { "" } else { " disabled" }
        );
        paths.push(name.clone());
        table.push(rule);
    }
    for s in &samples {
        evaluate_sample(&table, &paths, s)?;
    }
    println!(
        "PASS {} rules, {} requested forms. Check authored records only. No live load order or graph execution.",
        table.len(),
        catalog.len()
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("sfoar-check: {e}");
        std::process::exit(1)
    }
}
