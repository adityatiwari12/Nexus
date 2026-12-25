//! What Quick Look shows. Nothing in a file is ever run or followed: text is
//! shown as text, and images are decoded by the sandboxed web view.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use nexus_extract::{Extractor, Failure, Format, MAX_FILE};
use nexus_shared_types::{ErrorCode, NexusError, Preview};

/// Enough to recognise a document by.
const MAX_TEXT: usize = 256 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);
/// `FILE_FLAG_OPEN_NO_RECALL`: never downloads a file that is stored online.
const NO_RECALL: u32 = 0x0010_0000;

pub struct Previews {
    extractor: Mutex<Extractor>,
}

fn media_type(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "jfif" | "jpeg" | "jpg" => "image/jpeg",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => return None,
    })
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|text| text.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn open(path: &Path) -> Result<(File, u64), NexusError> {
    let open = || -> io::Result<_> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(NO_RECALL)
            .open(nexus_platform_win::verbatim(path))?;
        let size = file.metadata()?.file_size();
        Ok((file, size))
    };
    open().map_err(|error| NexusError::from_io(&error))
}

fn read(file: File, limit: u64) -> Result<Vec<u8>, NexusError> {
    let mut bytes = Vec::new();
    file.take(limit)
        .read_to_end(&mut bytes)
        .map_err(|error| NexusError::from_io(&error))?;
    Ok(bytes)
}

fn none(reason: &str) -> Preview {
    Preview::None {
        reason: reason.to_owned(),
    }
}

impl Previews {
    pub fn new(program: PathBuf, argument: &'static str) -> Self {
        Self {
            extractor: Mutex::new(Extractor::new(program, argument, TIMEOUT)),
        }
    }

    pub fn show(&self, path: &Path) -> Result<Preview, NexusError> {
        let extension = extension(path);
        let (file, size) = open(path)?;
        if size == 0 {
            return Ok(none("This file is empty."));
        }
        if let Some(media_type) = media_type(&extension) {
            return Ok(if size > MAX_FILE {
                none("This image is too large to preview.")
            } else {
                Preview::Image {
                    media_type: media_type.to_owned(),
                }
            });
        }
        let known = Format::of(&extension);
        // Unknown files may still be text. The rest of a long one is not needed.
        let format = known.unwrap_or(Format::Plain);
        let limit = if format == Format::Plain {
            MAX_TEXT as u64 * 2
        } else if size > MAX_FILE {
            return Ok(none("This document is too large to preview."));
        } else {
            MAX_FILE
        };
        let bytes = read(file, limit)?;
        let mut extractor = self
            .extractor
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let found = extractor.extract(format, &bytes, MAX_TEXT);
        // Other programs' memory matters more than the next preview's start.
        extractor.rest();
        Ok(match found {
            Ok(found) if found.text.trim().is_empty() => none(if format == Format::Plain {
                "This file has no text."
            } else {
                "This document has no text. It may consist of images, like a scan."
            }),
            Ok(found) => Preview::Text {
                text: found.text,
                truncated: found.truncated || (format == Format::Plain && size > limit),
                plain: format != Format::Plain,
            },
            Err(Failure::Encrypted) => none("This document is protected with a password."),
            Err(Failure::LimitReached) => none("This document is too complex to preview."),
            Err(Failure::Damaged) if known.is_some() => none("Nexus can’t read this file."),
            Err(Failure::Damaged) => none("There is no preview for this kind of file."),
            Err(Failure::Unavailable) => {
                return Err(NexusError::new(
                    ErrorCode::IoError,
                    "The preview could not be started.",
                ));
            }
        })
    }

    /// The bytes of an image `show` announced.
    pub fn image(&self, path: &Path) -> Result<Vec<u8>, NexusError> {
        let (file, size) = open(path)?;
        if media_type(&extension(path)).is_none() || size > MAX_FILE {
            return Err(NexusError::new(
                ErrorCode::Unsupported,
                "There is no preview for this file.",
            ));
        }
        read(file, MAX_FILE)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn announces_images_and_refuses_other_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let previews = Previews::new("missing.exe".into(), "");
        let [image, other, empty] = ["a.PNG", "a.exe", "empty.txt"].map(|n| dir.path().join(n));
        fs::write(&image, "png").unwrap();
        fs::write(&other, "MZ").unwrap();
        fs::write(&empty, "").unwrap();
        let expected = Preview::Image {
            media_type: "image/png".into(),
        };
        assert_eq!(previews.show(&image).unwrap(), expected);
        assert_eq!(previews.image(&image).unwrap(), b"png");
        assert!(previews.image(&other).is_err());
        assert!(matches!(previews.show(&empty), Ok(Preview::None { .. })));
        assert!(previews.show(&dir.path().join("missing")).is_err());
    }
}
