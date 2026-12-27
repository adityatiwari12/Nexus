//! What Quick Look shows. Nothing in a file is ever run or followed: text is
//! shown as text, images are decoded by the sandboxed web view, and
//! everything else is drawn by a restricted process.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use nexus_extract::{Extractor, Failure, Format, MAX_FILE, Shown, Viewer};
use nexus_shared_types::{ErrorCode, NexusError, Preview};
use nexus_thumbnails::{Maker, Pictured, pictured};

/// Enough to recognise a document by.
const MAX_TEXT: usize = 256 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);
/// The longest side of an image the web view can't decode by itself.
const PICTURE_SIDE: u32 = 1_920;
/// `FILE_FLAG_OPEN_NO_RECALL`: never downloads a file that is stored online.
const NO_RECALL: u32 = 0x0010_0000;

/// The arguments that start this program as one of its helpers.
#[derive(Clone, Copy)]
pub struct Helpers {
    pub text: &'static str,
    pub view: &'static str,
    pub picture: &'static str,
}

/// One version of a file.
type Version = (PathBuf, u64, u64);

struct View {
    viewer: Viewer,
    /// The document that is open.
    of: Option<Version>,
}

pub struct Previews {
    extractor: Mutex<Extractor>,
    view: Mutex<View>,
    maker: Mutex<Maker>,
}

/// A helper replaces itself after a failure, so a panic leaves nothing broken.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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

fn open(path: &Path) -> Result<(File, Version), NexusError> {
    let open = || -> io::Result<_> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(NO_RECALL)
            .open(nexus_platform_win::verbatim(path))?;
        let about = file.metadata()?;
        let version = (path.into(), about.file_size(), about.last_write_time());
        Ok((file, version))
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

fn unsupported() -> NexusError {
    NexusError::new(ErrorCode::Unsupported, "There is no preview for this file.")
}

impl Previews {
    pub fn new(program: &Path, helpers: Helpers) -> Self {
        Self {
            extractor: Mutex::new(Extractor::new(program.into(), helpers.text, TIMEOUT)),
            view: Mutex::new(View {
                viewer: Viewer::new(program.into(), helpers.view, TIMEOUT),
                of: None,
            }),
            maker: Mutex::new(Maker::new(program.into(), helpers.picture, TIMEOUT)),
        }
    }

    /// Opens a document for its pieces, unless it is open already.
    fn view(&self, version: Version, file: File, format: Format) -> Result<Shown, Failure> {
        let bytes = read(file, MAX_FILE).map_err(|_| Failure::Damaged)?;
        let mut view = lock(&self.view);
        view.of = None;
        let shown = view.viewer.open(format, &bytes)?;
        view.of = Some(version);
        Ok(shown)
    }

    pub fn show(&self, path: &Path) -> Result<Preview, NexusError> {
        let extension = extension(path);
        let (file, version) = open(path)?;
        let size = version.1;
        if size == 0 {
            return Ok(none("This file is empty."));
        }
        if let Some(media_type) = media_type(&extension) {
            return Ok(Preview::Image {
                media_type: media_type.to_owned(),
                still: false,
            });
        }
        if let Some(kind) = pictured(path) {
            return Ok(Preview::Image {
                media_type: "image/jpeg".to_owned(),
                still: kind == Pictured::Video,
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
        if format == Format::Pdf {
            match self.view(version, file, format) {
                Ok(Shown { layout, truncated }) => {
                    return Ok(Preview::Document { layout, truncated });
                }
                Err(Failure::Encrypted) => {
                    return Ok(none("This document is protected with a password."));
                }
                // Its text may still be readable.
                Err(_) => {}
            }
        }
        let bytes = read(open(path)?.0, limit)?;
        let mut extractor = lock(&self.extractor);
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
        let (file, (_, size, _)) = open(path)?;
        if media_type(&extension(path)).is_some() && size <= MAX_FILE {
            return read(file, MAX_FILE);
        }
        drop(file);
        let kind = pictured(path).ok_or_else(unsupported)?;
        let mut maker = lock(&self.maker);
        let made = maker.picture(path, PICTURE_SIDE);
        maker.rest();
        made.ok_or_else(|| {
            NexusError::new(
                ErrorCode::Unsupported,
                match kind {
                    Pictured::Image => "Windows can’t read this image.",
                    Pictured::Video => "Windows has no picture of this video.",
                },
            )
        })
    }

    /// A picture in the document that `show` announced last.
    pub fn piece(&self, path: &Path, index: u32, width: u32) -> Result<Vec<u8>, NexusError> {
        let (file, version) = open(path)?;
        let is_open = {
            let view = lock(&self.view);
            view.viewer.is_open() && view.of.as_ref() == Some(&version)
        };
        if !is_open {
            // It changed, or another page broke the process.
            let format = Format::of(&extension(path)).ok_or_else(unsupported)?;
            self.view(version.clone(), file, format)
                .map_err(|_| unsupported())?;
        }
        let mut view = lock(&self.view);
        if view.of.as_ref() != Some(&version) {
            return Err(unsupported());
        }
        view.viewer.piece(index, width).map_err(|_| {
            NexusError::new(
                ErrorCode::IoError,
                "This part of the document can’t be shown.",
            )
        })
    }

    /// Gives back what the open document takes.
    pub fn close(&self) {
        let mut view = lock(&self.view);
        view.viewer.close();
        view.of = None;
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn previews() -> Previews {
        let helpers = Helpers {
            text: "",
            view: "",
            picture: "",
        };
        Previews::new(Path::new("missing.exe"), helpers)
    }

    #[test]
    fn announces_images_and_refuses_other_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let previews = previews();
        let [image, other, empty] = ["a.PNG", "a.exe", "empty.txt"].map(|n| dir.path().join(n));
        fs::write(&image, "png").unwrap();
        fs::write(&other, "MZ").unwrap();
        fs::write(&empty, "").unwrap();
        let expected = Preview::Image {
            media_type: "image/png".into(),
            still: false,
        };
        assert_eq!(previews.show(&image).unwrap(), expected);
        assert_eq!(previews.image(&image).unwrap(), b"png");
        assert!(previews.image(&other).is_err());
        assert!(previews.piece(&other, 0, 100).is_err());
        assert!(matches!(previews.show(&empty), Ok(Preview::None { .. })));
        assert!(previews.show(&dir.path().join("missing")).is_err());
    }
}
