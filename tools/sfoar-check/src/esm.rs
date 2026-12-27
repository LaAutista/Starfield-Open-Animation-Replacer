//! Bounded streaming reader for the owning record headers in full masters.
//! No game loading or writes. Only the header and requested FormLists are decoded.
use crate::{Error, Result, check, file};
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufReader, Read};
use std::path::Path;

const MAX_BODY: usize = 4 * 1024 * 1024;
const MAX_DEPTH: usize = 32;

#[derive(Debug)]
pub struct Form {
    pub tag: [u8; 4],
    pub flags: u32,
    pub members: Option<Vec<(String, u32)>>,
}

fn u32_at(b: &[u8], start: usize) -> Result<u32> {
    let value = b.get(start..start + 4).ok_or("truncated word")?;
    Ok(u32::from_le_bytes(value.try_into()?))
}
fn body(raw: Vec<u8>, flags: u32) -> Result<Vec<u8>> {
    if flags & 0x40000 == 0 {
        return Ok(raw);
    }
    let expected = u32_at(&raw, 0)? as usize;
    check(expected <= MAX_BODY, "oversized compressed record")?;
    let unpacked = decompress_to_vec_zlib_with_limit(&raw[4..], expected)
        .map_err(|_| "invalid compressed record")?;
    check(
        unpacked.len() == expected,
        "record size differs from prefix",
    )?;
    Ok(unpacked)
}
fn fields(mut raw: &[u8], mut visit: impl FnMut(&[u8], &[u8]) -> Result<()>) -> Result<()> {
    let mut extended = None;
    while !raw.is_empty() {
        check(raw.len() >= 6, "truncated subrecord header")?;
        let tag = &raw[..4];
        let n = u16::from_le_bytes(raw[4..6].try_into()?) as usize;
        let wide = extended.take();
        let size = wide.unwrap_or(n);
        let suffix = &raw[6..];
        let payload = suffix.get(..size).ok_or("truncated subrecord body")?;
        if tag == b"XXXX" {
            check(size == 4 && wide.is_none(), "invalid extended field")?;
            extended = Some(u32_at(payload, 0)? as usize);
        } else {
            visit(tag, payload)?;
        }
        raw = &suffix[size..];
    }
    check(extended.is_none(), "orphaned extended field")
}
fn dependencies(data: &[u8], owner: &str) -> Result<Vec<String>> {
    let mut names = Vec::new();
    let mut header = false;
    fields(data, |key, bytes| {
        if key == b"HEDR" {
            check(bytes.len() == 12 && !header, "bad HEDR")?;
            header = true;
        }
        if key == b"MAST" {
            let value = bytes
                .strip_suffix(&[0])
                .ok_or("missing master terminator")?;
            check(
                !value.is_empty() && value.len() <= 259 && !value.contains(&0),
                "invalid master",
            )?;
            let name = std::str::from_utf8(value)?.to_ascii_lowercase();
            check(
                name != owner && !names.contains(&name) && names.len() < 253,
                "bad master list",
            )?;
            names.push(name);
        }
        Ok(())
    })?;
    check(header, "missing HEDR")?;
    names.push(owner.to_owned());
    Ok(names)
}
fn members(data: &[u8], names: &[String]) -> Result<Vec<(String, u32)>> {
    let mut out = Vec::new();
    fields(data, |tag, raw| {
        if tag == b"LNAM" {
            check(
                raw.len() == 4 && out.len() < 64,
                "invalid or oversized route list",
            )?;
            let key = u32_at(raw, 0)?;
            let name = names
                .get((key >> 24) as usize)
                .ok_or("unresolved route owner")?;
            let item = (name.clone(), key & 0xffffff);
            check(
                item.1 != 0 && !out.contains(&item),
                "null or duplicate route",
            )?;
            out.push(item);
        }
        Ok(())
    })?;
    Ok(out)
}

pub fn read(path: &Path, name: &str, wanted: &BTreeSet<u32>) -> Result<BTreeMap<u32, Form>> {
    let input = file(path)?;
    let total = input.metadata()?.len();
    check(
        (24..=8_589_934_592).contains(&total),
        "unsupported file size",
    )?;
    let mut stream = BufReader::with_capacity(131072, input);
    let mut boundaries = vec![total];
    let mut pos = 0u64;
    let mut names = Vec::new();
    let mut found = BTreeMap::new();
    let mut count = 0u32;
    while let Some(&limit) = boundaries.last() {
        if pos == limit {
            boundaries.pop();
            continue;
        }
        check(pos + 24 <= limit, "record header crosses group end")?;
        let mut b = [0u8; 24];
        stream.read_exact(&mut b)?;
        count += 1;
        check(count <= 12_000_000, "oversized record inventory")?;
        let tag: [u8; 4] = b[..4].try_into()?;
        let len = u32_at(&b, 4)? as u64;
        if &tag == b"GRUP" {
            check(
                !names.is_empty()
                    && (24..=limit - pos).contains(&len)
                    && boundaries.len() <= MAX_DEPTH,
                "invalid group",
            )?;
            boundaries.push(pos + len);
            pos += 24;
            continue;
        }
        let end = pos + 24 + len;
        check(end <= limit, "record runs past parent")?;
        let flags = u32_at(&b, 8)?;
        let id = u32_at(&b, 12)?;
        let local = id & 0xffffff;
        let header = pos == 0;
        check(
            (&tag == b"TES4") == header,
            "missing or duplicate TES4 header",
        )?;
        if header {
            check(
                flags & 0x701 == 1 && flags & 0x20 == 0 && id == 0,
                "expected an active full master",
            )?;
        }
        let keep = !header && (id >> 24) as usize + 1 == names.len() && wanted.contains(&local);
        let read_data = header || (keep && &tag == b"FLST");
        let raw = if read_data {
            check(len <= MAX_BODY as u64, "oversized record")?;
            let mut bytes = vec![0; len as usize];
            stream.read_exact(&mut bytes)?;
            body(bytes, flags)?
        } else {
            stream.seek_relative(len as i64)?;
            Vec::new()
        };
        if header {
            names = dependencies(&raw, name)?;
        }
        if keep {
            let key = format!("{name} 0x{local:X}");
            if flags & 0x20 != 0 {
                return Err(Error::from(format!("deleted form {key}")));
            }
            let entries = if &tag == b"FLST" {
                Some(members(&raw, &names)?)
            } else {
                None
            };
            let item = Form {
                tag,
                flags,
                members: entries,
            };
            if found.insert(local, item).is_some() {
                return Err(format!("duplicate {key}").into());
            }
        }
        pos = end;
    }
    for id in wanted {
        if !found.contains_key(id) {
            return Err(format!("{name} has no local form 0x{id:X}").into());
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::deflate::compress_to_vec_zlib;

    #[test]
    fn compressed_limit_and_subrecords() {
        let raw = b"LNAM\x04\x00\x00\x0a\x00\x01";
        let mut record = (raw.len() as u32).to_le_bytes().to_vec();
        record.extend(compress_to_vec_zlib(raw, 4));
        let names = ["stock.esm".to_owned(), "mine.esm".to_owned()];
        let data = body(record.clone(), 0x40000).unwrap();
        assert_eq!(
            members(&data, &names).unwrap(),
            vec![("mine.esm".into(), 0xa00)]
        );
        assert!(members(&data, &names[..1]).is_err());
        assert!(members(&data.repeat(2), &names).is_err());
        record[0] = 8;
        assert!(body(record, 0x40000).is_err());
        assert!(members(&data[..9], &names).is_err());
        assert!(members(b"XXXX\x04\0\x04\0\0\0", &names).is_err());
    }
}
