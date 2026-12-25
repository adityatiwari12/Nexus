use std::io::{BufReader, Cursor, Read};

use quick_xml::{Reader, escape::resolve_predefined_entity, events::Event};
use zip::{ZipArchive, result::ZipError};

use crate::{Failure, Text};

/// Bytes unpacked from one document, whatever its size claims.
const MAX_UNPACKED: u64 = 128 * 1024 * 1024;
const MAX_PARTS: usize = 2_000;
/// The start of files that Office encrypted, which are not ZIP archives.
const COMPOUND_FILE: &[u8] = &[0xd0, 0xcf, 0x11, 0xe0];

struct Document<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
    unpacked: u64,
}

/// What a caller sees of an XML file. Names have no prefix.
enum Node<'a> {
    Start(&'a str, &'a dyn Fn(&str) -> Option<String>),
    End(&'a str),
    Text(&'a str),
}

impl<'a> Document<'a> {
    fn open(bytes: &'a [u8]) -> Result<Self, Failure> {
        if bytes.starts_with(COMPOUND_FILE) {
            return Err(Failure::Encrypted);
        }
        let archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| Failure::Damaged)?;
        Ok(Self {
            archive,
            unpacked: 0,
        })
    }

    /// Parts named `prefix<number>.xml`, in the order of their numbers.
    fn numbered(&self, prefix: &str) -> Vec<String> {
        let mut parts: Vec<(u32, String)> = self
            .archive
            .file_names()
            .filter_map(|name| {
                let name = name.ok()?;
                let number = name.strip_prefix(prefix)?.strip_suffix(".xml")?;
                Some((number.parse().ok()?, name.clone().into_owned()))
            })
            .take(MAX_PARTS)
            .collect();
        parts.sort();
        parts.into_iter().map(|(_, name)| name).collect()
    }

    /// Calls `visit` for every node until it returns false. A part that does
    /// not exist is empty. Entities are never expanded from declarations.
    fn visit(&mut self, part: &str, mut visit: impl FnMut(Node) -> bool) -> Result<(), Failure> {
        let file = match self.archive.by_name(part) {
            Ok(file) => file,
            Err(ZipError::FileNotFound) => return Ok(()),
            Err(_) => return Err(Failure::Damaged),
        };
        let room = MAX_UNPACKED - self.unpacked;
        let mut limited = file.take(room);
        let result = Self::parse(&mut limited, &mut visit);
        let left = limited.limit();
        self.unpacked = MAX_UNPACKED - left;
        if left == 0 {
            return Err(Failure::LimitReached);
        }
        result
    }

    fn parse(source: impl Read, visit: &mut impl FnMut(Node) -> bool) -> Result<(), Failure> {
        let mut reader = Reader::from_reader(BufReader::new(source));
        reader.config_mut().expand_empty_elements = true;
        let mut buffer = Vec::new();
        loop {
            buffer.clear();
            let event = reader
                .read_event_into(&mut buffer)
                .map_err(|_| Failure::Damaged)?;
            let go_on = match &event {
                Event::Eof => return Ok(()),
                Event::Start(tag) => {
                    let attribute = |name: &str| {
                        let found = tag.try_get_attribute(name).ok()??;
                        Some(found.value.into_owned())
                    };
                    visit(Node::Start(tag.local_name().as_ref(), &attribute))
                }
                Event::End(tag) => visit(Node::End(tag.local_name().as_ref())),
                Event::Text(text) => visit(Node::Text(text)),
                Event::CData(text) => visit(Node::Text(text)),
                Event::GeneralRef(entity) => {
                    let character = entity.resolve_char_ref().ok().flatten();
                    match character {
                        Some(character) => visit(Node::Text(character.encode_utf8(&mut [0; 4]))),
                        None => visit(Node::Text(
                            resolve_predefined_entity(entity).unwrap_or_default(),
                        )),
                    }
                }
                _ => true,
            };
            if !go_on {
                return Ok(());
            }
        }
    }

    /// Text of paragraphs, as Word and PowerPoint write it.
    fn paragraphs(&mut self, part: &str, text: &mut Text) -> Result<(), Failure> {
        let mut inside = false;
        self.visit(part, |node| match node {
            Node::Start("t", _) => {
                inside = true;
                true
            }
            Node::End("t") => {
                inside = false;
                true
            }
            Node::Start("tab", _) => text.push(" "),
            Node::Start("br" | "cr", _) | Node::End("p") => text.line(),
            Node::Text(part) if inside => text.push(part),
            _ => true,
        })
    }
}

pub fn read_word(bytes: &[u8], text: &mut Text) -> Result<(), Failure> {
    let mut document = Document::open(bytes)?;
    if document
        .archive
        .index_for_name("word/document.xml")
        .is_none()
    {
        return Err(Failure::Damaged);
    }
    for part in ["document", "footnotes", "endnotes", "comments"] {
        document.paragraphs(&format!("word/{part}.xml"), text)?;
    }
    for prefix in ["word/header", "word/footer"] {
        for part in document.numbered(prefix) {
            document.paragraphs(&part, text)?;
        }
    }
    Ok(())
}

pub fn read_powerpoint(bytes: &[u8], text: &mut Text) -> Result<(), Failure> {
    let mut document = Document::open(bytes)?;
    let slides = document.numbered("ppt/slides/slide");
    if slides.is_empty() {
        return Err(Failure::Damaged);
    }
    for part in slides {
        document.paragraphs(&part, text)?;
    }
    for part in document.numbered("ppt/notesSlides/notesSlide") {
        document.paragraphs(&part, text)?;
    }
    Ok(())
}

/// Rows of all sheets, with cells separated by tabs. Formulas are left out,
/// their last results are not.
pub fn read_excel(bytes: &[u8], text: &mut Text) -> Result<(), Failure> {
    let mut document = Document::open(bytes)?;
    let shared = shared_strings(&mut document)?;
    let sheets = document.numbered("xl/worksheets/sheet");
    if sheets.is_empty() {
        return Err(Failure::Damaged);
    }
    for sheet in sheets {
        let mut value = String::new();
        let mut is_shared = false;
        let mut inside = false;
        let mut first = true;
        document.visit(&sheet, |node| match node {
            Node::Start("row", _) => {
                first = true;
                text.line()
            }
            Node::Start("c", attribute) => {
                value.clear();
                is_shared = attribute("t").as_deref() == Some("s");
                true
            }
            Node::Start("v" | "t", _) => {
                inside = true;
                true
            }
            Node::End("v" | "t") => {
                inside = false;
                true
            }
            Node::Text(part) if inside => {
                value.push_str(part);
                true
            }
            Node::End("c") if !value.is_empty() => {
                let cell = if is_shared {
                    let index = value.parse().ok();
                    index.and_then(|index: usize| shared.get(index))
                } else {
                    Some(&value)
                };
                let separated = std::mem::take(&mut first) || text.push("\t");
                separated && text.push(cell.map_or("", String::as_str))
            }
            _ => true,
        })?;
        text.line();
    }
    Ok(())
}

fn shared_strings(document: &mut Document) -> Result<Vec<String>, Failure> {
    let mut strings = Vec::new();
    let mut current = String::new();
    let mut inside = false;
    document.visit("xl/sharedStrings.xml", |node| {
        match node {
            Node::Start("si", _) => current.clear(),
            Node::End("si") => strings.push(std::mem::take(&mut current)),
            Node::Start("t", _) => inside = true,
            Node::End("t") => inside = false,
            Node::Text(part) if inside => current.push_str(part),
            _ => {}
        }
        true
    })?;
    Ok(strings)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;

    fn archive(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in parts {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    type Reading = fn(&[u8], &mut Text) -> Result<(), Failure>;

    fn read(reading: Reading, parts: &[(&str, &str)]) -> Result<String, Failure> {
        let mut text = Text::new(1000);
        reading(&archive(parts), &mut text)?;
        Ok(text.text)
    }

    #[test]
    fn word_paragraphs_become_lines() {
        let body = "<w:document><w:p><w:r><w:t>Tom &amp; J&#233;r</w:t></w:r><w:tab/>\
                    <w:r><w:t>ôme</w:t><w:instrText>PAGE</w:instrText></w:r></w:p>\
                    <w:p/><w:p><w:t>End</w:t></w:p></w:document>";
        let parts = [
            ("word/document.xml", body),
            ("word/header1.xml", "<w:p><w:t>Head</w:t></w:p>"),
        ];
        assert_eq!(
            read(read_word, &parts).unwrap(),
            "Tom & Jér ôme\nEnd\nHead\n"
        );
        assert_eq!(read(read_word, &[("a", "")]), Err(Failure::Damaged));
    }

    #[test]
    fn slides_are_in_order() {
        let slide = |text| format!("<p:sld><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:sld>");
        let (ten, two) = (slide("ten"), slide("two"));
        let parts = [
            ("ppt/slides/slide10.xml", ten.as_str()),
            ("ppt/slides/slide2.xml", two.as_str()),
            ("ppt/slides/_rels/slide2.xml.rels", "<x/>"),
        ];
        assert_eq!(read(read_powerpoint, &parts).unwrap(), "two\nten\n");
    }

    #[test]
    fn sheets_keep_rows_and_leave_out_formulas() {
        let strings = "<sst><si><t>Name</t></si><si><r><t>A</t></r><r><t>da</t></r></si></sst>";
        let sheet = r#"<worksheet><sheetData>
            <row><c t="s"><v>0</v></c><c t="inlineStr"><is><t>Sum</t></is></c></row>
            <row><c t="s"><v>1</v></c><c><f>SUM(A1)</f><v>42.5</v></c><c t="s"><v>99</v></c></row>
            </sheetData></worksheet>"#;
        let parts = [
            ("xl/sharedStrings.xml", strings),
            ("xl/worksheets/sheet1.xml", sheet),
        ];
        assert_eq!(
            read(read_excel, &parts).unwrap(),
            "Name\tSum\nAda\t42.5\t\n"
        );
    }

    #[test]
    fn declared_entities_are_not_expanded() {
        let body = r#"<!DOCTYPE d [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;">]>
            <w:p><w:t>x&b;y</w:t></w:p>"#;
        assert_eq!(
            read(read_word, &[("word/document.xml", body)]).unwrap(),
            "xy\n"
        );
    }

    #[test]
    fn unpacking_is_bounded() {
        let blank = " ".repeat(MAX_UNPACKED as usize + 1);
        let bytes = archive(&[("xl/sharedStrings.xml", &format!("<sst>{blank}</sst>"))]);
        assert!(bytes.len() < 1_000_000);
        let mut text = Text::new(1000);
        assert_eq!(read_excel(&bytes, &mut text), Err(Failure::LimitReached));
    }

    #[test]
    fn protected_and_damaged_files_are_told_apart() {
        let mut text = Text::new(10);
        let protected = [COMPOUND_FILE, &[0; 600]].concat();
        assert_eq!(read_word(&protected, &mut text), Err(Failure::Encrypted));
        assert_eq!(read_word(b"PK\x03\x04", &mut text), Err(Failure::Damaged));
    }
}
