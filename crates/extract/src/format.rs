/// How the text of a file is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Plain,
    Pdf,
    Word,
    Excel,
    PowerPoint,
}

const PLAIN: &[&str] = &[
    "bat", "c", "cfg", "cmd", "conf", "cpp", "cs", "css", "csv", "go", "h", "hpp", "htm", "html",
    "ini", "java", "js", "json", "jsonl", "jsx", "kt", "log", "lua", "markdown", "md", "php",
    "ps1", "py", "r", "rb", "rs", "rst", "scss", "sh", "sql", "srt", "swift", "tex", "toml", "ts",
    "tsv", "tsx", "txt", "vtt", "vue", "xml", "yaml", "yml",
];

impl Format {
    /// From a lowercase extension without its dot.
    pub fn of(extension: &str) -> Option<Self> {
        match extension {
            "pdf" => Some(Self::Pdf),
            "docx" | "docm" => Some(Self::Word),
            "xlsx" | "xlsm" => Some(Self::Excel),
            "pptx" | "pptm" => Some(Self::PowerPoint),
            _ => PLAIN
                .binary_search(&extension)
                .is_ok()
                .then_some(Self::Plain),
        }
    }

    pub(crate) fn code(self) -> u8 {
        match self {
            Self::Plain => 0,
            Self::Pdf => 1,
            Self::Word => 2,
            Self::Excel => 3,
            Self::PowerPoint => 4,
        }
    }

    pub(crate) fn from_code(code: u8) -> Option<Self> {
        [
            Self::Plain,
            Self::Pdf,
            Self::Word,
            Self::Excel,
            Self::PowerPoint,
        ]
        .into_iter()
        .find(|format| format.code() == code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_come_from_extensions() {
        assert!(PLAIN.is_sorted());
        assert_eq!(Format::of("md"), Some(Format::Plain));
        assert_eq!(Format::of("docm"), Some(Format::Word));
        assert_eq!(Format::of("exe"), None);
        assert_eq!(Format::from_code(9), None);
    }
}
