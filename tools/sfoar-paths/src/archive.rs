//! Read just the selected records from one self-contained Starfield general BA2.
//! No extraction, writes, game installation, loose override or mod-manager lookup.
use crate::{Result, ensure, path};
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

struct Entry {
    start: u64,
    packed: usize,
    size: usize,
}
pub struct Archive {
    handle: BufReader<File>,
    entries: BTreeMap<String, Entry>,
    remaining: usize,
}
impl Archive {
    pub fn open(source: &Path) -> Result<Self> {
        ensure(
            source.symlink_metadata()?.is_file(),
            "expected a regular Main.ba2",
        )?;
        let mut handle = BufReader::new(File::open(source)?);
        let length = handle.get_ref().metadata()?.len();
        let mut header = [0u8; 32];
        handle.read_exact(&mut header)?;
        ensure(
            &header[0..12] == b"BTDX\x02\0\0\0GNRL",
            "expected Starfield general BA2 v2",
        )?;
        let count = u32::from_le_bytes(header[12..16].try_into()?) as usize;
        let names = u64::from_le_bytes(header[16..24].try_into()?);
        ensure((1..=100_000).contains(&count), "unsupported file count")?;
        let min_data = 32 + 36 * count as u64;
        ensure(names >= min_data && names < length, "invalid name table")?;
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            let mut e = [0u8; 36];
            handle.read_exact(&mut e)?;
            let start = u64::from_le_bytes(e[16..24].try_into()?);
            let packed = u32::from_le_bytes(e[24..28].try_into()?) as usize;
            let size = u32::from_le_bytes(e[28..32].try_into()?) as usize;
            let end = start.checked_add(if packed > 0 { packed } else { size } as u64);
            ensure(
                start >= min_data
                    && end.is_some_and(|v| v <= names)
                    && e[32..36] == [0x0d, 0xf0, 0xad, 0xba],
                "invalid BA2 data span or sentinel",
            )?;
            records.push(Entry {
                start,
                packed,
                size,
            });
        }
        handle.seek(SeekFrom::Start(names))?;
        let mut entries = BTreeMap::new();
        for rec in records {
            let mut n = [0u8; 2];
            handle.read_exact(&mut n)?;
            let len = u16::from_le_bytes(n) as usize;
            ensure((1..=512).contains(&len), "bad BA2 member name length")?;
            let mut buf = vec![0u8; len];
            handle.read_exact(&mut buf)?;
            let key = path(std::str::from_utf8(&buf)?)?;
            ensure(
                entries.insert(key, rec).is_none(),
                "case-insensitive path collision",
            )?;
        }
        ensure(
            handle.stream_position()? == length,
            "trailing name table data",
        )?;
        Ok(Self {
            handle,
            entries,
            remaining: 512 * 1024 * 1024,
        })
    }
    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }
    pub fn get(&mut self, key: &str, limit: usize) -> Result<Vec<u8>> {
        let entry = self
            .entries
            .get(key)
            .ok_or_else(|| format!("missing {key}"))?;
        let size = entry.size;
        let span = if entry.packed == 0 {
            size
        } else {
            entry.packed
        };
        ensure(
            size > 0 && size <= limit && span <= limit + 65536,
            "oversize or empty member",
        )?;
        self.remaining = self
            .remaining
            .checked_sub(span + size)
            .ok_or("archive read limit exceeded")?;
        self.handle.seek(SeekFrom::Start(entry.start))?;
        let mut buf = vec![0u8; span];
        self.handle.read_exact(&mut buf)?;
        if entry.packed == 0 {
            return Ok(buf);
        }
        let bytes = decompress_to_vec_zlib_with_limit(&buf, size)
            .map_err(|_| format!("corrupt stream {key}"))?;
        ensure(bytes.len() == size, "BA2 size mismatch")?;
        Ok(bytes)
    }
}
