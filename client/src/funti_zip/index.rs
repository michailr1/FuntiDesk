//! ADR-030. List metadata only. Never read a member stream or use a name as a path.
use std::io::{self, Read, Seek, SeekFrom};

const MAX_INDEX: u64 = 8 * 1024 * 1024;
const MAX_PAGE: usize = 200;
const MAX_REPLY: usize = 128 * 1024 - 256;

// Freeze the validated directory, footer and ZIP64 locator area. zip 0.6
// re-reads these when allocating its index. Only local headers below the
// directory are read from the original handle by by_index_raw.
struct Index<R> {
    file: R,
    start: u64,
    bytes: Vec<u8>,
    pos: u64,
}

impl<R: Read + Seek> Read for Index<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = if self.pos < self.start {
            self.file.seek(SeekFrom::Start(self.pos))?;
            let limit = (self.start - self.pos).min(buf.len() as u64) as usize;
            self.file.read(&mut buf[..limit])?
        } else {
            let at = (self.pos - self.start).min(self.bytes.len() as u64) as usize;
            (&self.bytes[at..]).read(buf)?
        };
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R> Seek for Index<R> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let end = self.start + self.bytes.len() as u64;
        let pos = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => end.checked_add_signed(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
        };
        self.pos = pos.filter(|p| *p <= end).ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

fn index<R: Read + Seek>(mut file: R) -> Option<Index<R>> {
    let len = file.seek(SeekFrom::End(0)).ok()?;
    if !(22..u32::MAX as u64).contains(&len) {
        return None;
    }
    let start = len.saturating_sub(65535 + 22 + 20);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = vec![0; (len - start) as usize];
    file.read_exact(&mut bytes).ok()?;
    let end = bytes[..bytes.len() - 18].windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let footer = &bytes[end..];
    let count = u16::from_le_bytes([footer[10], footer[11]]);
    let size = u32::from_le_bytes(footer[12..16].try_into().ok()?) as u64;
    let offset = u32::from_le_bytes(footer[16..20].try_into().ok()?) as u64;
    let comment = u16::from_le_bytes([footer[20], footer[21]]) as usize;
    if footer[4..8] != [0; 4] || footer[8..10] != footer[10..12]
        || count > 10_000 || size > MAX_INDEX || size < 46 * count as u64
        || offset + size != start + end as u64 || footer.len() != 22 + comment
        || (end >= 20 && &bytes[end - 20..end - 16] == b"PK\x06\x07")
    {
        return None;
    }
    if offset < start {
        let mut prefix = vec![0; (start - offset) as usize];
        file.seek(SeekFrom::Start(offset)).ok()?;
        file.read_exact(&mut prefix).ok()?;
        prefix.extend_from_slice(&bytes);
        bytes = prefix;
    }
    Some(Index { file, start: start.min(offset), bytes, pos: 0 })
}

pub fn page<R: Read + Seek>(file: R, offset: usize) -> Option<String> {
    let mut zip = zip::ZipArchive::new(index(file)?).ok()?;
    let total = zip.len();
    if offset > total || (offset == total && total != 0) {
        return None;
    }
    let mut rows = Vec::new();
    let mut budget = MAX_REPLY - 64;
    for i in offset..total.min(offset + MAX_PAGE) {
        let entry = zip.by_index_raw(i).ok()?;
        let name = entry.name();
        if name.is_empty() || name.len() > 4096 || entry.size() > u32::MAX as u64 {
            return None;
        }
        let row = (name.to_owned(), entry.size());
        let cost = serde_json::to_vec(&row).ok()?.len() + 1;
        if cost > budget {
            break;
        }
        budget -= cost;
        rows.push(row);
    }
    serde_json::to_string(&(total, rows)).ok().filter(|s| s.len() <= MAX_REPLY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn archive(count: usize, prefix: &str) -> Vec<u8> {
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        out.set_comment("test");
        for i in 0..count {
            out.start_file(format!("{prefix}{i}"), zip::write::FileOptions::default()).unwrap();
            out.write_all(b"sample").unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    #[test]
    fn list_pages_and_empty() {
        let bytes = archive(201, "Фото/");
        let rows = |offset| {
            serde_json::from_str::<(usize, Vec<(String, u64)>)>(
                &page(Cursor::new(&bytes), offset).unwrap()
            ).unwrap()
        };
        assert_eq!(rows(0).1.len(), 200);
        assert_eq!(rows(200), (201, vec![("Фото/200".into(), 6)]));
        assert!(page(Cursor::new(bytes), 201).is_none());
        assert_eq!(page(Cursor::new(archive(0, "")), 0).as_deref(), Some("[0,[]]"));
    }

    #[test]
    fn invalid_footers() {
        assert!(page(Cursor::new(b"short"), 0).is_none());
        let bytes = archive(1, "doc");
        let end = bytes.len() - 26;
        for (at, replacement) in [
            (end + 4, vec![1]),
            (end + 8, vec![255; 4]),
            (end + 12, vec![255; 4]),
            (end + 16, vec![255; 4]),
            (end - 20, b"PK\x06\x07".to_vec()),
        ] {
            let mut bad = bytes.clone();
            bad[at..at + replacement.len()].copy_from_slice(&replacement);
            assert!(page(Cursor::new(bad), 0).is_none());
        }
    }

    #[test]
    fn bounded_and_display_only() {
        let bytes = archive(200, &"a".repeat(1200));
        let result = page(Cursor::new(bytes), 0).unwrap();
        assert!(result.len() <= MAX_REPLY);
        let (_, rows): (usize, Vec<(String, u64)>) = serde_json::from_str(&result).unwrap();
        assert!(!rows.is_empty() && rows.len() < 200);
        let bytes = archive(1, "../");
        assert_eq!(page(Cursor::new(bytes), 0).as_deref(), Some(r#"[1,[["../0",6]]]"#));
    }
}
