//! Strict CDVN validation. Payload bytes are copied, never recompiled or modified.
use crate::{Result, atomic_json, fail};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{BufWriter, Read, Write},
    os::unix::fs::{FileExt, MetadataExt},
    path::{Path, PathBuf},
};

const WRAP: u64 = 1 << 32;
pub const SHARD_LIMIT: u64 = 1 << 31;
const MAGIC: [u8; 4] = [0x9d, 0xa1, 0x46, 0x98];

#[derive(Debug)]
pub struct Record {
    pub offset: u64,
    pub key: [u8; 16],
    pub size: u32,
    pub wrapped: bool,
}

impl Record {
    // The index stores only the low 32 bits of a physical BIN position.
    fn identity(&self) -> (u32, [u8; 16], u32) {
        (self.offset as u32, self.key, self.size)
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub file: String,
    pub records: usize,
    pub wrapped_offsets: usize,
    pub bin_bytes: u64,
    pub toc_bytes: u64,
}

#[derive(Debug, PartialEq, Eq)]
struct Stamp(u64, u64, u64, i64, i64, i64, i64);
fn stamp(path: &Path) -> Result<Stamp> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() {
        return fail(
            "A shader file is a link or is not a normal file. Use a copy of the actual shader files instead.",
        );
    }
    Ok(Stamp(
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    ))
}
fn u32le(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes.try_into().expect("four-byte field"))
}

fn pair_stamp(toc: &Path) -> Result<(Stamp, Stamp)> {
    Ok((stamp(toc)?, stamp(&toc.with_extension("bin"))?))
}

pub fn read_records(toc_path: &Path) -> Result<(Vec<u8>, Vec<Record>, u64)> {
    inspect(toc_path, &pair_stamp(toc_path)?)
}

fn inspect(toc_path: &Path, before: &(Stamp, Stamp)) -> Result<(Vec<u8>, Vec<Record>, u64)> {
    let toc_len = before.0.2;
    if toc_len > 512 * 1024 * 1024 {
        return fail(
            "A shader index file is larger than this version can safely check (512 MiB). The original file was kept.",
        );
    }
    if toc_len < 32 || (toc_len - 32) % 24 != 0 {
        return fail(
            "A shader index file is incomplete or uses a format this version cannot read. The original file was kept.",
        );
    }
    // Bound the read even if another process appends to the index.
    let mut toc = vec![0; usize::try_from(toc_len)?];
    File::open(toc_path)?.read_exact(&mut toc)?;
    if &toc[..4] != b"CDVN" {
        return fail(
            "This version cannot read the shader index format. The original file was kept.",
        );
    }
    let bin = File::open(toc_path.with_extension("bin"))?;
    let length = before.1.2;
    let mut header = [0u8; 32];
    bin.read_exact_at(&mut header, 0)?;
    if header != toc[..32] {
        return fail(
            "A shader data file and its index do not match. Use a complete copy of the same saved shader folder.",
        );
    }
    let mut rows = Vec::with_capacity((toc.len() - 32) / 24);
    for entry in toc[32..].chunks_exact(24) {
        rows.push(Record {
            offset: u64::from(u32le(&entry[16..20])),
            key: entry[..16].try_into()?,
            size: u32le(&entry[20..24]),
            wrapped: false,
        });
    }
    rows.sort_unstable_by_key(Record::identity);
    let mut matched = if length > WRAP {
        vec![false; rows.len()]
    } else {
        Vec::new()
    };
    // Walk only real record boundaries. Payloads can contain bytes that look
    // like matching headers exactly 4 GiB from the real one.
    let mut cursor = 32u64;
    for i in 0..rows.len() {
        bin.read_exact_at(&mut header, cursor)?;
        let size = u32le(&header[28..32]);
        let end = cursor + 32 + u64::from(size);
        if header[..4] != MAGIC || size < 4 || end > length {
            return fail(
                "A saved shader entry is invalid or incomplete. The original file was kept.",
            );
        }
        let identity = (cursor as u32, <[u8; 16]>::try_from(&header[4..20])?, size);
        // Without wrapping the sorted index must already be in BIN order.
        // Otherwise each identity must resolve to exactly one unused slot.
        let slot = if length <= WRAP {
            i
        } else {
            rows.partition_point(|row| row.identity() < identity)
        };
        let row = rows
            .get_mut(slot)
            .filter(|row| row.identity() == identity)
            .ok_or(
                "A shader entry does not match its index. These files cannot be copied safely.",
            )?;
        if length > WRAP {
            if matched[slot] {
                return fail(
                    "More than one saved entry matches the same shader location. Copying stopped rather than guessing.",
                );
            }
            matched[slot] = true;
        }
        row.offset = cursor;
        row.wrapped = cursor >= WRAP;
        cursor = end;
    }
    if cursor != length {
        return fail(
            "The shader data file contains entries missing from its index. These files cannot be copied safely.",
        );
    }
    if length > WRAP {
        rows.sort_unstable_by_key(|row| row.offset);
    }
    if *before != pair_stamp(toc_path)? {
        return fail(
            "Shader files changed during the check. Fully exit Steam and any running games, then try again.",
        );
    }
    Ok((toc, rows, length))
}

fn walk(
    path: &Path,
    depth: usize,
    toc: &mut BTreeSet<PathBuf>,
    bins: &mut BTreeSet<PathBuf>,
) -> Result<()> {
    if depth > 12 {
        return fail(
            "The shader folder has too many nested folders. Choose the game's NVIDIA shader folder, not the entire Steam library.",
        );
    }
    for e in fs::read_dir(path)? {
        let e = e?;
        let p = e.path();
        let kind = e.file_type()?;
        if kind.is_symlink() {
            return fail(
                "The shader folder contains a symbolic link. Use a copy of the actual files instead.",
            );
        }
        if kind.is_dir() {
            walk(&p, depth + 1, toc, bins)?;
        } else if kind.is_file() {
            match p.extension().and_then(|v| v.to_str()) {
                Some("toc") => {
                    toc.insert(p);
                }
                Some("bin") => {
                    bins.insert(p);
                }
                _ => (),
            }
        }
    }
    Ok(())
}

pub fn pairs(source: &Path) -> Result<Vec<PathBuf>> {
    let (mut toc, mut bins) = (BTreeSet::new(), BTreeSet::new());
    walk(source, 0, &mut toc, &mut bins)?;
    if toc.is_empty() {
        return fail(
            "No saved NVIDIA shader files were found. You can skip copying and set up the game with enable instead.",
        );
    }
    if toc
        .iter()
        .map(|p| p.with_extension("bin"))
        .collect::<BTreeSet<_>>()
        != bins
    {
        return fail(
            "A shader file is missing its matching data or index file. Use a complete copy of the saved shader folder.",
        );
    }
    Ok(toc.into_iter().collect())
}

fn report(relative: &Path, toc: &[u8], rows: &[Record], length: u64) -> Report {
    Report {
        file: relative.to_string_lossy().into(),
        records: rows.len(),
        wrapped_offsets: rows.iter().filter(|r| r.wrapped).count(),
        bin_bytes: length,
        toc_bytes: toc.len() as u64,
    }
}

pub fn scan(source: &Path) -> Result<Vec<Report>> {
    let files = pairs(source)?;
    let mut out = Vec::with_capacity(files.len());
    for (i, path) in files.iter().enumerate() {
        let relative = path.strip_prefix(source)?;
        crate::progress(format_args!(
            "Checking saved shader file {}/{}: {}",
            i + 1,
            files.len(),
            relative.display()
        ));
        let (toc, rows, length) = read_records(path)?;
        out.push(report(relative, &toc, &rows, length));
    }
    Ok(out)
}

pub fn digest_file(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let n = f.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn write_shard(
    input: &File,
    header: &[u8],
    rows: &[Record],
    target: &Path,
    buffer: &mut [u8],
) -> Result<()> {
    let bin_path = target.with_extension("bin");
    let toc_path = target.with_extension("toc");
    let mut output = File::create_new(&bin_path)?;
    output.write_all(header)?;
    let mut hash = Sha256::new();
    hash.update(header);
    // The validator guarantees one contiguous span for each nonempty shard.
    let start = rows[0].offset;
    let last = &rows[rows.len() - 1];
    let end = last.offset + 32 + u64::from(last.size);
    let mut offset = start;
    while offset < end {
        let n = usize::try_from((end - offset).min(buffer.len() as u64))?;
        input.read_exact_at(&mut buffer[..n], offset)?;
        output.write_all(&buffer[..n])?;
        hash.update(&buffer[..n]);
        offset += n as u64;
    }
    output.sync_all()?;
    let mut index = BufWriter::new(File::create_new(&toc_path)?);
    index.write_all(header)?;
    for row in rows {
        index.write_all(&row.key)?;
        index.write_all(&u32::try_from(row.offset - start + 32)?.to_le_bytes())?;
        index.write_all(&row.size.to_le_bytes())?;
    }
    index.flush()?;
    index.get_ref().sync_all()?;
    crate::progress(format_args!(
        "Checking the copied file and its shader locations: {}",
        toc_path.display()
    ));
    if digest_file(&bin_path)? != format!("{:x}", hash.finalize()) {
        return fail(
            "The copied shader file does not match the original. The incomplete copy was not saved.",
        );
    }
    let (_, checked, _) = read_records(&toc_path)?;
    if checked.len() != rows.len() || checked.iter().any(|r| r.wrapped) {
        return fail(
            "The copied file's shader locations did not pass the safety check. The incomplete copy was not saved.",
        );
    }
    Ok(())
}

// Resolve the existing prefix without creating anything. The same directory
// supplies the filesystem's free space when the target parent does not exist.
fn copy_destination(source: &Path, destination: &Path) -> Result<(PathBuf, PathBuf)> {
    crate::progress(
        "Checking the copy's destination. Existing Shader Guard files will not be overwritten.",
    );
    let destination = std::path::absolute(destination)?;
    if destination.try_exists()? || destination.is_symlink() {
        return fail(
            "This game already has a Shader Guard folder. Existing files were kept, so copying stopped. Reuse them or move that folder to a backup before trying again.",
        );
    }
    if destination.file_name().is_none() {
        return fail("The shader copy's destination has no folder name.");
    }
    let mut ancestor = destination
        .parent()
        .ok_or("The shader copy needs a parent folder.")?;
    while !ancestor.try_exists()? {
        if ancestor.is_symlink() || ancestor.file_name().is_none() {
            return fail(
                "The shader copy needs a valid destination folder. Check the path and try again.",
            );
        }
        ancestor = ancestor
            .parent()
            .ok_or("The shader copy needs a parent folder.")?;
    }
    let existing = ancestor.canonicalize()?;
    if !existing.is_dir() {
        return fail("The shader copy needs a folder. A file blocks the destination path.");
    }
    let target = existing.join(destination.strip_prefix(ancestor)?);
    if target.starts_with(source) || source.starts_with(&target) {
        return fail(
            "The original shader folder and the copy must be in separate locations. Choose a destination outside the original folder.",
        );
    }
    // Creating entries requires write/search access. Syncing their parent also
    // requires opening it for reading. This preflight does not reserve access.
    let path = std::ffi::CString::new(existing.as_os_str().as_encoded_bytes())?;
    // The CString keeps the directory path valid for this call.
    if unsafe { libc::access(path.as_ptr(), libc::R_OK | libc::W_OK | libc::X_OK) } != 0 {
        return fail(format!(
            "Cannot save the shader copy in {}: {}",
            existing.display(),
            std::io::Error::last_os_error()
        ));
    }
    Ok((target, existing))
}

pub fn preview(source: &Path, destination: &Path, limit: u64) -> Result<Vec<Report>> {
    copy_cache(source, destination, limit, false)
}

pub fn recover(source: &Path, destination: &Path, limit: u64) -> Result<Vec<Report>> {
    copy_cache(source, destination, limit, true)
}

fn copy_cache(source: &Path, destination: &Path, limit: u64, apply: bool) -> Result<Vec<Report>> {
    let source = source.canonicalize()?;
    let (destination, existing) = copy_destination(&source, destination)?;
    let parent = destination
        .parent()
        .ok_or("The shader copy needs a parent folder.")?;
    crate::progress("Checking that the saved shader files can be copied safely.");
    let files = pairs(&source)?;
    let before = files
        .iter()
        .map(|path| pair_stamp(path))
        .collect::<Result<Vec<_>>>()?;
    let required = before
        .iter()
        .try_fold(64 * 1024 * 1024u64, |sum, (toc, bin)| {
            sum.checked_add(bin.2)?.checked_add(toc.2)
        })
        .ok_or("The saved shader files are too large for this version to copy safely.")?;
    let available = crate::free_space(&existing)?;
    crate::progress(format_args!(
        "Checking free space: about {} MiB needed, {} MiB available.",
        required.div_ceil(1024 * 1024),
        available / (1024 * 1024)
    ));
    if available < required {
        return fail(format!(
            "Not enough free disk space to keep a separate copy. Make sure about {} MiB is free, then try again. The original shader files were kept.",
            required.div_ceil(1024 * 1024)
        ));
    }
    let stage = if apply {
        crate::durable_dir(parent)?;
        if parent.canonicalize()? != parent {
            return fail("The destination changed during the check. Check the path and try again.");
        }
        Some(
            tempfile::Builder::new()
                .prefix(".shader-guard-")
                .tempdir_in(parent)?,
        )
    } else {
        None
    };
    let mut reports = Vec::with_capacity(files.len());
    let mut names = BTreeSet::new();
    let mut buffer = Vec::new();
    for (i, (path, stamps)) in files.iter().zip(&before).enumerate() {
        let relative = path.strip_prefix(&source)?;
        crate::progress(format_args!(
            "{} saved shader file {}/{}: {}",
            if apply { "Copying" } else { "Checking" },
            i + 1,
            files.len(),
            relative.display()
        ));
        let (toc, rows, length) = inspect(path, stamps)?;
        reports.push(report(relative, &toc, &rows, length));
        if rows.iter().any(|row| 64 + u64::from(row.size) >= limit) {
            return fail(
                "One saved shader entry is too large to copy safely with this version. The original file was kept.",
            );
        }
        let Some(stage) = &stage else { continue };
        let directory = stage.path().join("nvidia").join(
            relative
                .parent()
                .ok_or("A saved shader file has no parent folder. Copying stopped.")?,
        );
        crate::durable_dir(&directory)?;
        if rows.is_empty() {
            continue;
        }
        let header: [u8; 32] = toc[..32].try_into()?;
        drop(toc);
        let input = File::open(path.with_extension("bin"))?;
        let stem = format!(
            "sg_{:x}",
            Sha256::digest(relative.as_os_str().as_encoded_bytes())
        );
        buffer.resize(1024 * 1024, 0);
        let mut start = 0;
        let mut shard = 0;
        while start < rows.len() {
            let mut end = start;
            let mut length = 32u64;
            while end < rows.len() {
                let bytes = 32 + u64::from(rows[end].size);
                if length + bytes >= limit {
                    break;
                }
                length += bytes;
                end += 1;
            }
            let name = format!("{}_{shard}", &stem[..23]);
            crate::progress(format_args!("Copying part {} of this file.", shard + 1));
            write_shard(
                &input,
                &header,
                &rows[start..end],
                &directory.join(&name),
                &mut buffer,
            )?;
            names.insert(name);
            shard += 1;
            start = end;
        }
        File::open(&directory)?.sync_all()?;
    }
    let Some(stage) = stage else {
        return Ok(reports);
    };
    if !names.is_empty() {
        let mut manifest =
            BufWriter::new(File::create_new(stage.path().join("readonly-names.txt"))?);
        for (i, name) in names.iter().enumerate() {
            if i > 0 {
                manifest.write_all(b";")?;
            }
            manifest.write_all(name.as_bytes())?;
        }
        manifest.write_all(b"\n")?;
        manifest.flush()?;
        manifest.get_ref().sync_all()?;
    }
    // atomic_json syncs the stage root after both manifest entries exist.
    atomic_json(&stage.path().join("recovery.json"), &reports)?;
    crate::progress("Checking that the original shader files did not change while copying.");
    if pairs(&source)? != files
        || files
            .iter()
            .zip(&before)
            .any(|(p, s)| pair_stamp(p).ok().as_ref() != Some(s))
    {
        return fail(
            "Shader files changed while copying. The incomplete copy was not saved. Fully exit Steam and any running games, then try again.",
        );
    }
    crate::progress(format_args!(
        "Saving the checked shader copy: {}",
        destination.display()
    ));
    let parent = File::open(parent)?;
    crate::rename_new(stage.path(), &destination)?;
    parent.sync_all()?;
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(dir: &Path, records: &[(u8, u32)]) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join("cache.toc");
        let mut toc = vec![0; 32];
        toc[..4].copy_from_slice(b"CDVN");
        let bin = File::create(path.with_extension("bin")).unwrap();
        bin.write_all_at(&toc, 0).unwrap();
        let mut offset = 32u64;
        for &(key, size) in records {
            let mut header = [0; 32];
            header[..4].copy_from_slice(&MAGIC);
            header[4..20].fill(key);
            header[28..].copy_from_slice(&size.to_le_bytes());
            bin.write_all_at(&header, offset).unwrap();
            toc.extend([key; 16]);
            toc.extend((offset as u32).to_le_bytes());
            toc.extend(size.to_le_bytes());
            offset += 32 + u64::from(size);
        }
        bin.set_len(offset).unwrap();
        fs::write(&path, toc).unwrap();
        path
    }

    #[test]
    fn ignores_a_matching_header_inside_another_records_payload() {
        let tmp = tempfile::tempdir().unwrap();
        let path = fixture(tmp.path(), &[(1, 8), (2, u32::MAX - 31), (3, 4)]);
        let bin = File::options()
            .read(true)
            .write(true)
            .open(path.with_extension("bin"))
            .unwrap();
        let mut fake = [0; 32];
        bin.read_exact_at(&mut fake, 32).unwrap();
        bin.write_all_at(&fake, WRAP + 32).unwrap();
        let mut toc = fs::read(&path).unwrap();
        toc[32..].rotate_left(48);
        fs::write(&path, toc).unwrap();
        let (_, rows, _) = read_records(&path).unwrap();
        assert_eq!(rows[0].offset, 32);
        assert_eq!(rows[1].offset, 72);
        assert_eq!(rows[2].offset, WRAP + 72);
        assert!(rows[2].wrapped);
    }

    #[test]
    fn rejects_identical_entries_at_two_real_boundaries() {
        let tmp = tempfile::tempdir().unwrap();
        let path = fixture(tmp.path(), &[(1, u32::MAX - 31); 2]);
        assert!(read_records(&path).is_err());
    }

    #[test]
    fn preview_enforces_the_strict_shard_limit_without_creating_parents() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        fixture(&source, &[(1, 8), (2, 4)]);
        let target = tmp.path().join("new/games/42");
        assert!(preview(&source, &target, 72).is_err());
        let reports = preview(&source, &target, 73).unwrap();
        assert_eq!(reports[0].records, 2);
        assert!(!tmp.path().join("new").exists());
        assert!(recover(&source, &target, 72).is_err());
        assert!(!target.exists());
    }

    #[test]
    fn preview_rejects_existing_and_aliased_destinations() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        fixture(&source, &[(1, 4)]);
        let alias = tmp.path().join("alias");
        std::os::unix::fs::symlink(&source, &alias).unwrap();
        let existing = tmp.path().join("games");
        fs::create_dir(&existing).unwrap();
        assert!(preview(&source, &existing, SHARD_LIMIT).is_err());
        assert!(preview(&source, &alias.join("new/42"), SHARD_LIMIT).is_err());
        assert!(!source.join("new").exists());
    }

    #[test]
    fn an_unmatched_second_pair_discards_the_first_staged_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        fixture(&source.join("first"), &[(1, 8)]);
        let path = fixture(&source.join("second"), &[(2, 8)]);
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .write_all_at(&[3; 16], 32)
            .unwrap();
        let target = tmp.path().join("games/42");
        assert!(preview(&source, &target, SHARD_LIMIT).is_err());
        assert!(recover(&source, &target, SHARD_LIMIT).is_err());
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 0);
    }

    #[test]
    fn copies_across_record_and_buffer_boundaries() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        let path = fixture(&source, &[(1, 8), (2, 1024 * 1024), (3, 12)]);
        let bin = path.with_extension("bin");
        File::options()
            .write(true)
            .open(&bin)
            .unwrap()
            .write_all_at(b"crossing", 1024 * 1024 + 29)
            .unwrap();
        let target = tmp.path().join("games/42");
        recover(&source, &target, SHARD_LIMIT).unwrap();
        let files = pairs(&target.join("nvidia")).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(fs::read(&files[0]).unwrap(), fs::read(path).unwrap());
        assert_eq!(
            fs::read(files[0].with_extension("bin")).unwrap(),
            fs::read(bin).unwrap()
        );
    }
}
