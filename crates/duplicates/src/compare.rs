use std::{
    collections::{HashMap, HashSet},
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
};

use nexus_filesystem::{CancelFlag, Found, is_cloud_only, ms_from_filetime};
use nexus_platform_win::{identity, verbatim};

use crate::path_of;

/// Most files of the same size already differ here.
const END: u64 = 16 * 1024;
const CHUNK: usize = 1024 * 1024;
/// The file is read once from start to end, and is never downloaded.
const FLAGS: u32 = 0x0800_0000 | 0x0010_0000;

#[derive(Default)]
pub struct Split {
    pub groups: Vec<Vec<Found>>,
    pub skipped: u32,
}

/// Opens a file that is still the one the index knows.
fn open(found: &Found) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(FLAGS)
        .open(verbatim(&path_of(found)))?;
    check(&file, found)?;
    Ok(file)
}

fn check(file: &File, found: &Found) -> io::Result<()> {
    let live = file.metadata()?;
    let same = live.file_size() == found.size
        && live.creation_time() == found.created
        && ms_from_filetime(live.last_write_time().cast_signed()) == found.modified_ms
        && !is_cloud_only(live.file_attributes());
    if same {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

/// Reads the beginning and the end.
fn sample(found: &Found) -> io::Result<blake3::Hash> {
    let mut file = open(found)?;
    let mut hasher = blake3::Hasher::new();
    let mut part = Vec::with_capacity(END as usize);
    (&mut file).take(END).read_to_end(&mut part)?;
    hasher.update(&part);
    file.seek(SeekFrom::Start(found.size.saturating_sub(END)))?;
    part.clear();
    (&mut file).take(END).read_to_end(&mut part)?;
    hasher.update(&part);
    Ok(hasher.finalize())
}

fn whole(
    found: &Found,
    cancel: &CancelFlag,
    progress: &mut dyn FnMut(u64),
) -> io::Result<blake3::Hash> {
    let mut file = open(found)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0; CHUNK];
    loop {
        cancel.check().map_err(|_| io::ErrorKind::Interrupted)?;
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        progress(read as u64);
    }
    // A program may have written to it meanwhile.
    check(&file, found)?;
    Ok(hasher.finalize())
}

/// Splits files of the same size into groups with the same content.
pub fn split(files: Vec<Found>, cancel: &CancelFlag, progress: &mut dyn FnMut(u64)) -> Split {
    let mut result = Split::default();
    // Names of one file are not copies: removing one frees nothing.
    let mut known = HashSet::new();
    let mut samples: HashMap<blake3::Hash, Vec<Found>> = HashMap::new();
    for found in files {
        if cancel.check().is_err() {
            return result;
        }
        let read = identity(&path_of(&found)).and_then(|file| Ok((file, sample(&found)?)));
        match read {
            Ok((file, hash)) => {
                if known.insert((file.volume, file.id)) {
                    samples.entry(hash).or_default().push(found);
                }
            }
            Err(_) => result.skipped += 1,
        }
    }
    let mut read = 0;
    for files in samples.into_values().filter(|files| files.len() > 1) {
        let mut equal: HashMap<blake3::Hash, Vec<Found>> = HashMap::new();
        for found in files {
            let hash = whole(&found, cancel, &mut |bytes| {
                read += bytes;
                progress(read);
            });
            if cancel.check().is_err() {
                return result;
            }
            match hash {
                Ok(hash) => equal.entry(hash).or_default().push(found),
                Err(_) => result.skipped += 1,
            }
        }
        let copies = equal.into_values().filter(|files| files.len() > 1);
        result.groups.extend(copies);
    }
    result
}
