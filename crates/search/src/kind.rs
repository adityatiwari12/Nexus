/// A broad kind of file, decided by its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Folder,
    Pdf,
    Text,
    Spreadsheet,
    Presentation,
    Image,
    Video,
    Audio,
    Archive,
    Application,
    Other,
}

impl Kind {
    pub const fn bit(self) -> u16 {
        1 << self as u8
    }

    /// `name` must be lowercase.
    pub fn of_file(name: &str) -> Self {
        let Some((_, extension)) = name.rsplit_once('.') else {
            return Self::Other;
        };
        match extension {
            "pdf" => Self::Pdf,
            "doc" | "docx" | "docm" | "odt" | "rtf" | "txt" | "md" | "epub" | "pages" | "tex" => {
                Self::Text
            }
            "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" | "csv" | "tsv" | "numbers" => {
                Self::Spreadsheet
            }
            "ppt" | "pptx" | "pptm" | "ppsx" | "odp" | "key" => Self::Presentation,
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" | "heic" | "heif" | "avif"
            | "tif" | "tiff" | "ico" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "psd" => {
                Self::Image
            }
            "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" | "mpg" | "mpeg" | "3gp"
            | "flv" | "m2ts" => Self::Video,
            "mp3" | "wav" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wma" | "aiff" | "mid" => {
                Self::Audio
            }
            "zip" | "7z" | "rar" | "gz" | "tar" | "tgz" | "bz2" | "xz" | "zst" | "iso" => {
                Self::Archive
            }
            "exe" | "msi" | "msix" | "msixbundle" | "appx" | "appxbundle" => Self::Application,
            _ => Self::Other,
        }
    }
}

/// What a word in the search text says about the type of a file.
pub struct TypeWord {
    pub label: &'static str,
    pub kinds: u16,
    pub extensions: &'static [&'static str],
    /// Text the name must contain as well.
    pub term: Option<&'static str>,
}

const fn kinds(label: &'static str, kinds: u16) -> TypeWord {
    TypeWord {
        label,
        kinds,
        extensions: &[],
        term: None,
    }
}

const fn extensions(label: &'static str, extensions: &'static [&'static str]) -> TypeWord {
    TypeWord {
        label,
        kinds: 0,
        extensions,
        term: None,
    }
}

/// What people make, save and open, but not what programs write for themselves,
/// such as logs, settings and code.
pub const MY_FILES: TypeWord = kinds(
    "My files",
    Kind::Pdf.bit()
        | Kind::Text.bit()
        | Kind::Spreadsheet.bit()
        | Kind::Presentation.bit()
        | Kind::Image.bit()
        | Kind::Video.bit()
        | Kind::Audio.bit()
        | Kind::Archive.bit()
        | Kind::Application.bit(),
);

/// `followed` tells whether a word such as "files" comes next.
pub fn type_word(word: &str, followed: bool) -> Option<TypeWord> {
    Some(match word {
        "pdf" | "pdfs" => kinds("PDF", Kind::Pdf.bit()),
        "document" | "documents" | "docs" => kinds(
            "Documents",
            Kind::Pdf.bit() | Kind::Text.bit() | Kind::Spreadsheet.bit() | Kind::Presentation.bit(),
        ),
        "image" | "images" | "photo" | "photos" | "picture" | "pictures" | "pic" | "pics" => {
            kinds("Images", Kind::Image.bit())
        }
        "screenshot" | "screenshots" => TypeWord {
            term: Some("screenshot"),
            ..kinds("Screenshots", Kind::Image.bit())
        },
        "video" | "videos" | "movie" | "movies" => kinds("Videos", Kind::Video.bit()),
        "audio" | "music" | "song" | "songs" => kinds("Audio", Kind::Audio.bit()),
        "spreadsheet" | "spreadsheets" => kinds("Spreadsheets", Kind::Spreadsheet.bit()),
        "presentation" | "presentations" => kinds("Presentations", Kind::Presentation.bit()),
        "archive" | "archives" => kinds("Archives", Kind::Archive.bit()),
        "installer" | "installers" => kinds("Applications", Kind::Application.bit()),
        "folder" | "folders" => kinds("Folders", Kind::Folder.bit()),
        "excel" => extensions("Excel", &["xls", "xlsx", "xlsm", "xlsb"]),
        "powerpoint" => extensions("PowerPoint", &["ppt", "pptx", "pptm", "ppsx"]),
        // An everyday word unless it clearly names the program.
        "word" if followed => extensions("Word", &["doc", "docx", "docm"]),
        "text" if followed => extensions("Text", &["txt", "md"]),
        "zip" | "zips" => extensions("ZIP", &["zip"]),
        _ => return None,
    })
}
