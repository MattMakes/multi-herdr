use std::collections::HashSet;
use std::io::Read;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};

const MAX_UNPACKED_BYTES: usize = 256 * 1024 * 1024;

const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];

pub struct Entry {
    pub name: String,
    pub contents: Option<Vec<u8>>,
    executable: bool,
}

pub fn unpack(archive: &[u8], dest: &Path) -> Result<()> {
    let entries = read(archive)?;
    std::fs::create_dir_all(dest).with_context(|| format!("creating {}", dest.display()))?;
    entries
        .iter()
        .try_for_each(|entry| write(entry, &dest.join(&entry.name)))
}

pub fn read(archive: &[u8]) -> Result<Vec<Entry>> {
    read_within(archive, MAX_UNPACKED_BYTES)
}

fn read_within(archive: &[u8], limit: usize) -> Result<Vec<Entry>> {
    let entries = if archive.starts_with(&GZIP_MAGIC) {
        tar::read(archive, limit)
    } else {
        zip::read(archive, limit)
    }?;
    let mut names = HashSet::new();
    for entry in &entries {
        if !names.insert(&entry.name) {
            bail!("the archive holds the entry '{}' twice", entry.name);
        }
    }
    Ok(entries)
}

fn write(entry: &Entry, path: &Path) -> Result<()> {
    let Some(contents) = &entry.contents else {
        return std::fs::create_dir_all(path)
            .with_context(|| format!("creating {}", path.display()));
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(path, contents).with_context(|| format!("writing {}", path.display()))?;
    if entry.executable {
        mark_executable(path)?;
    }
    Ok(())
}

#[cfg(unix)]
fn mark_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .with_context(|| format!("marking {} executable", path.display()))
}

#[cfg(not(unix))]
fn mark_executable(_path: &Path) -> Result<()> {
    Ok(())
}

fn contained_name(raw: &str) -> Result<String> {
    let parts: Vec<&str> = raw
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if raw.starts_with('/') || raw.contains(['\\', ':', '\0']) || parts.contains(&"..") {
        bail!("archive entry {raw:?} escapes the extraction directory; refusing to install");
    }
    Ok(parts.join("/"))
}

fn file_name(raw: &str) -> Result<String> {
    let name = contained_name(raw)?;
    if name.is_empty() || raw.ends_with('/') {
        bail!("archive entry {raw:?} is a file with the name of a folder");
    }
    Ok(name)
}

fn slice(bytes: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    at.checked_add(len)
        .and_then(|end| bytes.get(at..end))
        .context("the archive is truncated")
}

mod zip {
    use super::*;

    const DIRECTORY_END: &[u8] = b"PK\x05\x06";
    const DIRECTORY_END_LEN: usize = 22;
    const DIRECTORY_ENTRY: &[u8] = b"PK\x01\x02";
    const DIRECTORY_ENTRY_LEN: usize = 46;
    const LOCAL_HEADER: &[u8] = b"PK\x03\x04";
    const LOCAL_HEADER_LEN: usize = 30;
    const ZIP64_LOCATOR: &[u8] = b"PK\x06\x07";
    const ZIP64_LOCATOR_LEN: usize = 20;
    const ENCRYPTED_FLAGS: usize = 1 | 1 << 6 | 1 << 13;
    const STORED: usize = 0;
    const DEFLATED: usize = 8;

    struct Listed<'a> {
        name: &'a str,
        method: usize,
        crc: usize,
        packed: usize,
        size: usize,
        mode: usize,
        header_at: usize,
    }

    pub(super) fn read(archive: &[u8], limit: usize) -> Result<Vec<Entry>> {
        let (files, directory, count) = split(archive)?;
        let listed = list(directory, count)?;
        let total: usize = listed.iter().map(|entry| entry.size).sum();
        ensure!(
            total <= limit,
            "the archive unpacks to more than {limit} bytes"
        );
        listed.iter().map(|entry| entry_of(files, entry)).collect()
    }

    fn split(archive: &[u8]) -> Result<(&[u8], &[u8], usize)> {
        let end_at = directory_end(archive).context("this is not a valid zip archive")?;
        let end = &archive[end_at..];
        let (disk, directory_disk) = (u16_at(end, 4)?, u16_at(end, 6)?);
        let (on_this_disk, count) = (u16_at(end, 8)?, u16_at(end, 10)?);
        let (len, start) = (u32_at(end, 12)?, u32_at(end, 16)?);
        let has_locator = end_at
            .checked_sub(ZIP64_LOCATOR_LEN)
            .is_some_and(|at| archive[at..].starts_with(ZIP64_LOCATOR));
        if has_locator || count == 0xffff || is_zip64(len) || is_zip64(start) {
            bail!("the archive is a zip64 archive, which is not supported");
        }
        ensure!(
            disk == 0 && directory_disk == 0 && on_this_disk == count,
            "the zip archive has more than 1 part"
        );
        ensure!(
            start.checked_add(len) == Some(end_at),
            "the directory of the zip archive is not where its end record says"
        );
        Ok((&archive[..start], &archive[start..end_at], count))
    }

    fn directory_end(archive: &[u8]) -> Option<usize> {
        let last = archive.len().checked_sub(DIRECTORY_END_LEN)?;
        let first = last.saturating_sub(0xffff);
        (first..=last).rev().find(|at| {
            let end = &archive[*at..];
            end.starts_with(DIRECTORY_END)
                && u16_at(end, 20).is_ok_and(|comment| DIRECTORY_END_LEN + comment == end.len())
        })
    }

    fn list(directory: &[u8], count: usize) -> Result<Vec<Listed<'_>>> {
        let mut rest = directory;
        let mut listed = Vec::new();
        while !rest.is_empty() {
            let (entry, len) = listed_entry(rest)?;
            listed.push(entry);
            rest = &rest[len..];
        }
        ensure!(
            listed.len() == count,
            "the zip archive lists {} entries and says {count}",
            listed.len()
        );
        Ok(listed)
    }

    fn listed_entry(record: &[u8]) -> Result<(Listed<'_>, usize)> {
        ensure!(
            record.starts_with(DIRECTORY_ENTRY),
            "the directory of the zip archive is damaged"
        );
        let name_len = u16_at(record, 28)?;
        let len = DIRECTORY_ENTRY_LEN + name_len + u16_at(record, 30)? + u16_at(record, 32)?;
        slice(record, 0, len)?;
        let name = std::str::from_utf8(slice(record, DIRECTORY_ENTRY_LEN, name_len)?)
            .context("the name of a zip entry is not UTF-8")?;
        ensure!(
            u16_at(record, 8)? & ENCRYPTED_FLAGS == 0,
            "archive entry {name:?} is encrypted"
        );
        let entry = Listed {
            name,
            method: u16_at(record, 10)?,
            crc: u32_at(record, 16)?,
            packed: u32_at(record, 20)?,
            size: u32_at(record, 24)?,
            mode: u16_at(record, 40)?,
            header_at: u32_at(record, 42)?,
        };
        if [entry.packed, entry.size, entry.header_at]
            .into_iter()
            .any(is_zip64)
        {
            bail!("archive entry {name:?} is a zip64 entry, which is not supported");
        }
        Ok((entry, len))
    }

    fn entry_of(files: &[u8], listed: &Listed) -> Result<Entry> {
        let raw = listed.name;
        let is_folder = match listed.mode & 0o170000 {
            0 => raw.ends_with('/'),
            0o100000 => false,
            0o040000 => true,
            _ => bail!("archive entry {raw:?} is not a file or a folder"),
        };
        let contents = contents(files, listed).with_context(|| format!("reading {raw:?}"))?;
        if is_folder {
            ensure!(contents.is_empty(), "the folder entry {raw:?} holds data");
            return Ok(Entry {
                name: contained_name(raw)?,
                contents: None,
                executable: false,
            });
        }
        Ok(Entry {
            name: file_name(raw)?,
            contents: Some(contents),
            executable: listed.mode & 0o111 != 0,
        })
    }

    fn contents(files: &[u8], listed: &Listed) -> Result<Vec<u8>> {
        let packed = packed_bytes(files, listed)?;
        let contents = match listed.method {
            STORED => packed.to_vec(),
            DEFLATED => inflate(packed, listed.size)?,
            other => bail!("the compression method {other} is not supported"),
        };
        ensure!(contents.len() == listed.size, "the size is wrong");
        let mut crc = flate2::Crc::new();
        crc.update(&contents);
        ensure!(crc.sum() as usize == listed.crc, "the CRC is wrong");
        Ok(contents)
    }

    fn packed_bytes<'a>(files: &'a [u8], listed: &Listed) -> Result<&'a [u8]> {
        let header = slice(files, listed.header_at, LOCAL_HEADER_LEN)?;
        let name_at = listed.header_at + LOCAL_HEADER_LEN;
        let name_len = u16_at(header, 26)?;
        let agrees = header.starts_with(LOCAL_HEADER)
            && u16_at(header, 8)? == listed.method
            && slice(files, name_at, name_len)? == listed.name.as_bytes();
        ensure!(agrees, "the entry does not match the directory");
        slice(
            files,
            name_at + name_len + u16_at(header, 28)?,
            listed.packed,
        )
    }

    fn inflate(packed: &[u8], size: usize) -> Result<Vec<u8>> {
        let mut contents = Vec::new();
        let mut decoder = flate2::read::DeflateDecoder::new(packed);
        (&mut decoder)
            .take(size as u64 + 1)
            .read_to_end(&mut contents)
            .context("the compressed data is damaged")?;
        ensure!(
            decoder.total_in() == packed.len() as u64,
            "the size is wrong"
        );
        Ok(contents)
    }

    fn is_zip64(value: usize) -> bool {
        value == 0xffff_ffff
    }

    fn u16_at(bytes: &[u8], at: usize) -> Result<usize> {
        let field = slice(bytes, at, 2)?;
        Ok(usize::from(field[0]) | usize::from(field[1]) << 8)
    }

    fn u32_at(bytes: &[u8], at: usize) -> Result<usize> {
        Ok(u16_at(bytes, at)? | u16_at(bytes, at + 2)? << 16)
    }
}

mod tar {
    use super::*;

    const BLOCK: usize = 512;
    const CHECKSUM: std::ops::Range<usize> = 148..156;

    pub(super) fn read(archive: &[u8], limit: usize) -> Result<Vec<Entry>> {
        let tar = gunzip(archive, limit)?;
        let mut entries = Vec::new();
        let mut long_name = None;
        let mut at = 0;
        loop {
            let header = slice(&tar, at, BLOCK)?;
            if header.iter().all(|byte| *byte == 0) {
                return Ok(entries);
            }
            verify_checksum(header)?;
            let size = octal(&header[124..136])?;
            let body = slice(&tar, at + BLOCK, size)?;
            at += BLOCK + size.next_multiple_of(BLOCK);
            match header[156] {
                b'L' => long_name = Some(text(body)?),
                b'x' => long_name = pax_path(body)?.or(long_name),
                kind => {
                    let name = match long_name.take() {
                        Some(name) => name,
                        None => header_name(header)?,
                    };
                    entries.push(entry_of(&name, kind, octal(&header[100..108])?, body)?);
                }
            }
        }
    }

    fn gunzip(archive: &[u8], limit: usize) -> Result<Vec<u8>> {
        let mut tar = Vec::new();
        flate2::read::GzDecoder::new(archive)
            .take(limit as u64 + 1)
            .read_to_end(&mut tar)
            .context("this is not a valid .tar.gz archive")?;
        ensure!(
            tar.len() <= limit,
            "the archive unpacks to more than {limit} bytes"
        );
        Ok(tar)
    }

    fn entry_of(raw: &str, kind: u8, mode: usize, body: &[u8]) -> Result<Entry> {
        match kind {
            b'0' | 0 => Ok(Entry {
                name: file_name(raw)?,
                contents: Some(body.to_vec()),
                executable: mode & 0o111 != 0,
            }),
            b'5' => Ok(Entry {
                name: contained_name(raw)?,
                contents: None,
                executable: false,
            }),
            _ => bail!("archive entry {raw:?} is not a file or a folder"),
        }
    }

    fn verify_checksum(header: &[u8]) -> Result<()> {
        let sum: usize = header
            .iter()
            .enumerate()
            .map(|(at, byte)| if CHECKSUM.contains(&at) { b' ' } else { *byte })
            .map(usize::from)
            .sum();
        ensure!(
            octal(&header[CHECKSUM])? == sum,
            "the checksum of a tar header is wrong"
        );
        Ok(())
    }

    fn header_name(header: &[u8]) -> Result<String> {
        let name = text(&header[..100])?;
        let prefix = if &header[257..263] == b"ustar\0" {
            text(&header[345..500])?
        } else {
            String::new()
        };
        Ok(if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        })
    }

    fn pax_path(records: &[u8]) -> Result<Option<String>> {
        let mut rest = records;
        let mut path = None;
        while !rest.is_empty() {
            let (key, value, len) = pax_record(rest).context("a pax header is damaged")?;
            if key == b"size" || key.starts_with(b"GNU.sparse") {
                bail!(
                    "the pax header {:?} is not supported",
                    String::from_utf8_lossy(key)
                );
            }
            if key == b"path" {
                path = Some(text(value)?);
            }
            rest = &rest[len..];
        }
        Ok(path)
    }

    fn pax_record(rest: &[u8]) -> Option<(&[u8], &[u8], usize)> {
        let space = rest.iter().position(|b| *b == b' ')?;
        let len = std::str::from_utf8(&rest[..space]).ok()?.parse().ok()?;
        let record = rest.get(space + 1..len)?.strip_suffix(b"\n")?;
        let equals = record.iter().position(|b| *b == b'=')?;
        Some((&record[..equals], &record[equals + 1..], len))
    }

    fn text(field: &[u8]) -> Result<String> {
        let len = field.iter().position(|b| *b == 0).unwrap_or(field.len());
        String::from_utf8(field[..len].to_vec()).context("a name in the tar archive is not UTF-8")
    }

    fn octal(field: &[u8]) -> Result<usize> {
        let digits = text(field).context("a tar header is damaged")?;
        usize::from_str_radix(digits.trim(), 8).context("a number in a tar header is not octal")
    }
}

#[cfg(test)]
pub mod fixture {
    pub fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut files = Vec::new();
        let mut directory = Vec::new();
        for (name, contents) in entries {
            let mut crc = flate2::Crc::new();
            crc.update(contents);
            let size = contents.len() as u32;
            let mut shared = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            for number in [crc.sum(), size, size, name.len() as u32] {
                shared.extend(number.to_le_bytes());
            }
            directory.extend(b"PK\x01\x02\x14\x00");
            directory.extend(&shared);
            directory.extend([0; 10]);
            directory.extend((files.len() as u32).to_le_bytes());
            directory.extend(name.as_bytes());
            files.extend(b"PK\x03\x04");
            files.extend(&shared);
            files.extend(name.as_bytes());
            files.extend(*contents);
        }
        let count = (entries.len() as u16).to_le_bytes();
        let start = (files.len() as u32).to_le_bytes();
        let len = (directory.len() as u32).to_le_bytes();
        files.extend(directory);
        files.extend(b"PK\x05\x06\0\0\0\0");
        files.extend(count.iter().chain(&count).chain(&len).chain(&start));
        files.extend([0, 0]);
        files
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLAGS: usize = 8;
    const CRC: usize = 16;
    const PACKED: usize = 20;
    const SIZE: usize = 24;
    const MODE: usize = 40;

    fn refusal(archive: &[u8]) -> String {
        match read(archive) {
            Ok(entries) => panic!("{} entries were read", entries.len()),
            Err(error) => format!("{error:#}"),
        }
    }

    fn zip_with_field(at: usize, value: &[u8]) -> Vec<u8> {
        let mut archive = fixture::zip(&[("herdr.exe", b"binary")]);
        let directory = archive
            .windows(4)
            .position(|bytes| bytes == b"PK\x01\x02")
            .unwrap();
        archive[directory + at..][..value.len()].copy_from_slice(value);
        archive
    }

    fn tar_header(name: &str, kind: u8, size: usize) -> Vec<u8> {
        let mut header = vec![0; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..107].copy_from_slice(b"0000644");
        header[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
        header[156] = kind;
        header[148..156].fill(b' ');
        let sum: usize = header.iter().map(|b| usize::from(*b)).sum();
        header[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        header
    }

    fn tar_entry(name: &str, kind: u8, body: &[u8]) -> Vec<u8> {
        let mut entry = tar_header(name, kind, body.len());
        entry.extend(body);
        entry.resize(entry.len().next_multiple_of(512), 0);
        entry
    }

    fn gzip(tar: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(tar).unwrap();
        gz.finish().unwrap()
    }

    fn tar_gz(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut tar = entries.concat();
        tar.extend([0; 1024]);
        gzip(&tar)
    }

    #[test]
    fn unpack_writes_every_entry_including_nested_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = fixture::zip(&[
            ("herdr.exe", b"binary"),
            ("conpty/conpty.dll", b"dll"),
            ("conpty/x64/OpenConsole.exe", b"console"),
            ("docs/readme.txt", b"docs"),
        ]);

        unpack(&bytes, tmp.path()).unwrap();
        assert_eq!(
            std::fs::read(tmp.path().join("herdr.exe")).unwrap(),
            b"binary"
        );
        assert_eq!(
            std::fs::read(tmp.path().join("conpty").join("conpty.dll")).unwrap(),
            b"dll"
        );
        assert!(tmp
            .path()
            .join("conpty")
            .join("x64")
            .join("OpenConsole.exe")
            .exists());
        assert!(tmp.path().join("docs").join("readme.txt").exists());
    }

    #[test]
    fn unpack_refuses_path_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        let bytes = fixture::zip(&[("../escaped.txt", b"pwned")]);

        let err = unpack(&bytes, &dest).unwrap_err().to_string();
        assert!(err.contains("escapes the extraction directory"), "{err}");
        assert!(!tmp.path().join("escaped.txt").exists());
    }

    #[test]
    fn unpack_refuses_an_absolute_path() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = fixture::zip(&[("/rooted.txt", b"pwned")]);

        let err = unpack(&bytes, tmp.path()).unwrap_err().to_string();
        assert!(err.contains("escapes the extraction directory"), "{err}");
        assert!(!tmp.path().join("rooted.txt").exists());
    }

    #[test]
    fn unpack_rejects_a_non_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let err = unpack(b"not a zip at all", tmp.path())
            .unwrap_err()
            .to_string();
        assert!(err.contains("not a valid zip archive"), "{err}");
    }

    #[test]
    fn unpack_writes_nothing_when_a_later_entry_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = fixture::zip(&[("good.txt", b"good"), ("../bad.txt", b"bad")]);

        assert!(unpack(&bytes, tmp.path()).is_err());
        assert!(!tmp.path().join("good.txt").exists());
    }

    #[test]
    fn names_that_leave_the_folder_are_refused_in_both_formats() {
        for name in ["../a", "a/../../b", "/a", "a\\b", "C:/a", "C:a"] {
            for archive in [
                fixture::zip(&[(name, b"x")]),
                tar_gz(&[tar_entry(name, b'0', b"x")]),
            ] {
                let err = refusal(&archive);
                assert!(err.contains("escapes the extraction directory"), "{err}");
            }
        }
    }

    #[test]
    fn an_entry_that_is_there_twice_is_refused_in_both_formats() {
        let entry = tar_entry("a", b'0', b"x");
        for archive in [
            fixture::zip(&[("a", b"x"), ("./a", b"y")]),
            tar_gz(&[entry.clone(), entry]),
        ] {
            let err = refusal(&archive);
            assert!(err.contains("the entry 'a' twice"), "{err}");
        }
    }

    #[test]
    fn a_zip_with_an_unsupported_or_wrong_field_is_refused() {
        let zip64 = [0xff; 4];
        for (at, value, reason) in [
            (FLAGS, &[1, 0][..], "is encrypted"),
            (FLAGS, &[0, 0x20], "is encrypted"),
            (PACKED, &zip64, "zip64"),
            (SIZE, &zip64, "zip64"),
            (MODE, &[0xff, 0xa1], "is not a file or a folder"),
            (CRC, &[0; 4], "the CRC is wrong"),
            (SIZE, &[5, 0, 0, 0], "the size is wrong"),
            (PACKED, &[0, 1, 0, 0], "the archive is truncated"),
            (SIZE, &[0, 0, 0, 0x7f], "more than 268435456 bytes"),
        ] {
            let err = refusal(&zip_with_field(at, value));
            assert!(err.contains(reason), "{reason}: {err}");
        }
    }

    #[test]
    fn a_zip64_end_record_is_refused() {
        let mut archive = fixture::zip(&[("a", b"x")]);
        let end = archive.len() - 22;
        archive[end + 8..end + 12].fill(0xff);
        assert!(refusal(&archive).contains("zip64"));
    }

    #[test]
    fn a_zip_cut_at_any_byte_is_refused() {
        let archive = fixture::zip(&[("a", b"one"), ("b/c", b"two")]);
        for len in 0..archive.len() {
            assert!(read(&archive[..len]).is_err(), "{len} bytes were accepted");
        }
    }

    #[test]
    fn a_tar_gz_cut_at_any_byte_is_refused() {
        let archive = tar_gz(&[tar_entry("a", b'0', b"one")]);
        for len in 0..archive.len() {
            assert!(read(&archive[..len]).is_err(), "{len} bytes were accepted");
        }
    }

    #[test]
    fn a_tar_that_ends_inside_an_entry_is_refused() {
        let entry = tar_entry("a", b'0', &[7; 600]);
        for len in [0, 100, 512, 1000, entry.len()] {
            let err = refusal(&gzip(&entry[..len]));
            assert!(err.contains("the archive is truncated"), "{len}: {err}");
        }
    }

    #[test]
    fn a_tar_gz_with_a_wrong_crc_is_refused() {
        let mut archive = tar_gz(&[tar_entry("a", b'0', b"one")]);
        let crc = archive.len() - 8;
        archive[crc] ^= 1;
        let err = refusal(&archive);
        assert!(err.contains("not a valid .tar.gz archive"), "{err}");
    }

    #[test]
    fn a_tar_header_with_a_wrong_checksum_is_refused() {
        let mut entry = tar_entry("a", b'0', b"one");
        entry[0] = b'b';
        assert!(refusal(&tar_gz(&[entry])).contains("the checksum of a tar header"));
    }

    #[test]
    fn a_tar_link_or_device_is_refused() {
        for kind in *b"123467gKS" {
            let err = refusal(&tar_gz(&[tar_entry("a", kind, b"")]));
            assert!(err.contains("is not a file or a folder"), "{err}");
        }
    }

    #[test]
    fn a_pax_size_or_sparse_header_is_refused() {
        for record in ["9 size=1\n", "22 GNU.sparse.major=1\n"] {
            let err = refusal(&tar_gz(&[
                tar_entry("pax", b'x', record.as_bytes()),
                tar_entry("a", b'0', b"x"),
            ]));
            assert!(err.contains("is not supported"), "{err}");
        }
    }

    #[test]
    fn a_pax_path_is_read_beside_a_value_that_is_not_text() {
        let entries = read(&tar_gz(&[
            tar_entry("pax", b'x', b"15 xattr=\xff\n\xfe=\0\n13 path=long\n"),
            tar_entry("short", b'0', b"x"),
        ]))
        .unwrap();
        assert_eq!(entries[0].name, "long");
    }

    #[test]
    fn a_damaged_pax_header_is_refused() {
        for record in [
            "",
            "0 ",
            "x path=a\n",
            "99 path=a\n",
            "9 path=a\n",
            "7 path\n",
        ] {
            let err = refusal(&tar_gz(&[tar_entry(
                "pax",
                b'x',
                format!("{record} ").as_bytes(),
            )]));
            assert!(err.contains("a pax header is damaged"), "{record:?}: {err}");
        }
    }

    #[test]
    fn an_archive_over_the_limit_is_refused_in_both_formats() {
        for archive in [
            fixture::zip(&[("a", &[0; 3000]), ("b", &[0; 3000])]),
            tar_gz(&[tar_entry("a", b'0', &[0; 6000])]),
        ] {
            assert!(read_within(&archive, 10_000).is_ok());
            let err = read_within(&archive, 5_000).err().unwrap().to_string();
            assert!(err.contains("more than 5000 bytes"), "{err}");
        }
    }

    #[cfg(unix)]
    mod of_the_system {
        use super::*;
        use std::collections::BTreeMap;
        use std::process::Command;

        type Tree = BTreeMap<String, Option<(Vec<u8>, bool)>>;

        fn run(program: &str, args: &[&str], dir: &Path) {
            let out = Command::new(program)
                .args(args)
                .current_dir(dir)
                .env("COPYFILE_DISABLE", "1")
                .output()
                .unwrap_or_else(|e| panic!("this test needs the program {program}: {e}"));
            assert!(out.status.success(), "{program} {args:?}: {out:?}");
        }

        fn source() -> (tempfile::TempDir, Tree) {
            let tmp = tempfile::tempdir().unwrap();
            let deep = format!("top/{0}/{0}/{0}", "folder-with-a-long-name-".repeat(5));
            let text = "a line that compresses well\n".repeat(20_000);
            let mut tree = Tree::from([
                ("top/horch".into(), Some((text.into_bytes(), true))),
                ("top/tiny".into(), Some((b"x".to_vec(), false))),
                ("top/empty".into(), Some((Vec::new(), false))),
                ("top/caf\u{e9}".into(), Some((b"accent".to_vec(), false))),
                (format!("{deep}/file"), Some((b"deep".to_vec(), false))),
                ("top/folder".into(), None),
            ]);
            for (at, _) in deep.match_indices('/').chain([(deep.len(), "")]) {
                tree.insert(deep[..at].to_string(), None);
            }
            for (name, body) in &tree {
                let entry = Entry {
                    name: name.clone(),
                    contents: body.as_ref().map(|(contents, _)| contents.clone()),
                    executable: body.as_ref().is_some_and(|(_, executable)| *executable),
                };
                write(&entry, &tmp.path().join(name)).unwrap();
            }
            (tmp, tree)
        }

        fn tree_of(archive: &Path) -> Tree {
            read(&std::fs::read(archive).unwrap())
                .unwrap()
                .into_iter()
                .map(|e| (e.name, e.contents.map(|c| (c, e.executable))))
                .collect()
        }

        #[test]
        fn a_zip_reads_back_as_its_source() {
            let (tmp, tree) = source();
            run("zip", &["-q", "-r", "a.zip", "top"], tmp.path());
            assert!(tree_of(&tmp.path().join("a.zip")) == tree);
        }

        #[test]
        fn a_tar_gz_of_each_format_reads_back_as_its_source() {
            let (tmp, tree) = source();
            let gnu = if cfg!(target_os = "macos") {
                "--format=gnutar"
            } else {
                "--format=gnu"
            };
            for args in [
                &["-czf", "a.tar.gz", "top"][..],
                &[gnu, "-czf", "a.tar.gz", "top"],
                &["--format=pax", "-czf", "a.tar.gz", "top"],
            ] {
                run("tar", args, tmp.path());
                assert!(tree_of(&tmp.path().join("a.tar.gz")) == tree, "{args:?}");
            }
        }

        #[test]
        fn a_symlink_is_refused_in_both_formats() {
            let tmp = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink("/etc/hosts", tmp.path().join("link")).unwrap();
            run("zip", &["-q", "-y", "a.zip", "link"], tmp.path());
            run("tar", &["-czf", "a.tar.gz", "link"], tmp.path());
            for archive in ["a.zip", "a.tar.gz"] {
                let err = refusal(&std::fs::read(tmp.path().join(archive)).unwrap());
                assert!(err.contains("is not a file or a folder"), "{err}");
            }
        }
    }
}
