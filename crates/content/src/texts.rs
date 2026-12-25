use std::path::Path;

use nexus_index::{Document, TextMatch};
use nexus_search::Query;
use tantivy::{
    Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, TantivyError, Term,
    collector::TopDocs,
    query::{BooleanQuery, FuzzyTermQuery, Occur, PhraseQuery, Query as TextQuery, TermQuery},
    schema::{BytesOptions, FAST, Field, IndexRecordOption, STORED, Schema, TEXT, Value},
    tokenizer::{TextAnalyzer, Token},
};

use crate::ledger::{Key, key};

const WRITER_MEMORY: usize = 50_000_000;
/// Shorter words are only found whole.
const MIN_PREFIX: usize = 3;
/// Matches looked at to find the most telling part of a document.
const MAX_COMPARED: usize = 300;
const EXCERPT_BEFORE: usize = 40;
const EXCERPT_LENGTH: usize = 200;

type Result<T> = tantivy::Result<T>;

#[derive(Clone, Copy)]
struct Fields {
    key: Field,
    size: Field,
    modified: Field,
    text: Field,
}

/// The words of all documents that were read.
#[derive(Clone)]
pub struct Texts {
    index: Index,
    fields: Fields,
    reader: IndexReader,
}

fn key_bytes((file_id, created): Key) -> [u8; 16] {
    let mut bytes = [0; 16];
    bytes[..8].copy_from_slice(&file_id.to_le_bytes());
    bytes[8..].copy_from_slice(&created.to_le_bytes());
    bytes
}

fn key_from(bytes: &[u8]) -> Option<Key> {
    let (file_id, created) = bytes.split_first_chunk::<8>()?;
    Some((
        u64::from_le_bytes(*file_id),
        i64::from_le_bytes(created.try_into().ok()?),
    ))
}

impl Texts {
    pub fn open(folder: &Path) -> Result<Self> {
        std::fs::create_dir_all(folder)?;
        let mut schema = Schema::builder();
        let fields = Fields {
            key: schema.add_bytes_field("key", BytesOptions::default().set_indexed().set_fast()),
            size: schema.add_u64_field("size", FAST),
            modified: schema.add_i64_field("modified", FAST),
            text: schema.add_text_field("text", TEXT | STORED),
        };
        let folder = tantivy::directory::MmapDirectory::open(folder)?;
        let index = Index::open_or_create(folder, schema.build())?;
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        Ok(Self {
            index,
            fields,
            reader,
        })
    }

    pub fn writer(&self) -> Result<IndexWriter> {
        self.index.writer_with_num_threads(1, WRITER_MEMORY)
    }

    pub fn put(&self, writer: &IndexWriter, document: &Document, text: &str) -> Result<()> {
        let key = key(document);
        self.remove(writer, key);
        let mut stored = TantivyDocument::new();
        stored.add_bytes(self.fields.key, &key_bytes(key));
        stored.add_u64(self.fields.size, document.size);
        stored.add_i64(self.fields.modified, document.modified);
        stored.add_text(self.fields.text, text);
        writer.add_document(stored).map(drop)
    }

    pub fn remove(&self, writer: &IndexWriter, key: Key) {
        writer.delete_term(Term::from_field_bytes(self.fields.key, &key_bytes(key)));
    }

    pub fn commit(&self, writer: &mut IndexWriter) -> Result<()> {
        writer.commit()?;
        self.reader.reload()
    }

    /// Rewrites the files that still hold text of removed documents.
    pub fn purge(&self, writer: &mut IndexWriter) -> Result<()> {
        let old: Vec<_> = self
            .index
            .searchable_segment_metas()?
            .into_iter()
            .filter(|segment| segment.num_deleted_docs() > 0)
            .map(|segment| segment.id())
            .collect();
        if !old.is_empty() {
            writer.merge(&old).wait()?;
            self.reader.reload()?;
        }
        writer.garbage_collect_files().wait().map(drop)
    }

    fn analyzer(&self) -> Option<TextAnalyzer> {
        self.index.tokenizer_for_field(self.fields.text).ok()
    }

    /// The words of each term, as the index splits them.
    fn words(&self, terms: &[String]) -> Vec<Vec<String>> {
        let Some(mut analyzer) = self.analyzer() else {
            return Vec::new();
        };
        let split = |term: &String| {
            let mut words = Vec::new();
            let mut stream = analyzer.token_stream(term);
            stream.process(&mut |token: &Token| words.push(token.text.clone()));
            words
        };
        terms.iter().map(split).collect()
    }

    /// All terms must be in the text, in any order. The words of one term
    /// must follow each other.
    fn query(&self, query: &Query) -> Option<Box<dyn TextQuery>> {
        let term = |word: &String| Term::from_field_text(self.fields.text, word);
        let part = |words: &Vec<String>| -> Option<Box<dyn TextQuery>> {
            match words.as_slice() {
                [] => None,
                [word] => {
                    let whole = TermQuery::new(term(word), IndexRecordOption::WithFreqs);
                    let mut either: Vec<(Occur, Box<dyn TextQuery>)> =
                        vec![(Occur::Should, Box::new(whole))];
                    if word.chars().count() >= MIN_PREFIX {
                        let start = FuzzyTermQuery::new_prefix(term(word), 0, false);
                        either.push((Occur::Should, Box::new(start)));
                    }
                    Some(Box::new(BooleanQuery::new(either)))
                }
                several => Some(Box::new(PhraseQuery::new(
                    several.iter().map(term).collect(),
                ))),
            }
        };
        let wanted = self.words(&query.terms);
        if wanted.is_empty() {
            return None;
        }
        let mut parts = Vec::new();
        for words in &wanted {
            parts.push((Occur::Must, part(words)?));
        }
        for words in &self.words(&query.excluded) {
            parts.extend(part(words).map(|part| (Occur::MustNot, part)));
        }
        Some(Box::new(BooleanQuery::new(parts)))
    }

    /// Documents that contain the words, best first.
    pub fn search(&self, query: &Query, limit: usize) -> Result<Vec<TextMatch>> {
        let Some(query) = self.query(query) else {
            return Ok(Vec::new());
        };
        let searcher = self.reader.searcher();
        let best = searcher.search(&query, &TopDocs::with_limit(limit).order_by_score())?;
        let mut columns = Vec::new();
        for segment in searcher.segment_readers() {
            let fast = segment.fast_fields();
            columns.push((fast.bytes("key")?, fast.u64("size")?, fast.i64("modified")?));
        }
        let mut bytes = Vec::new();
        let mut found = Vec::with_capacity(best.len());
        for (_, address) in best {
            let (keys, sizes, times) = &columns[address.segment_ord as usize];
            let Some(keys) = keys else { continue };
            let doc = address.doc_id;
            let (Some(ordinal), Some(size), Some(modified)) = (
                keys.term_ords(doc).next(),
                sizes.first(doc),
                times.first(doc),
            ) else {
                continue;
            };
            bytes.clear();
            keys.ord_to_bytes(ordinal, &mut bytes)?;
            if let Some((file_id, created)) = key_from(&bytes) {
                found.push(TextMatch {
                    file_id,
                    created,
                    size,
                    modified,
                });
            }
        }
        Ok(found)
    }

    /// The part of a document that says most about these terms.
    pub fn excerpt(&self, key: Key, terms: &[String]) -> Result<Option<String>> {
        let searcher = self.reader.searcher();
        let by_key = TermQuery::new(
            Term::from_field_bytes(self.fields.key, &key_bytes(key)),
            IndexRecordOption::Basic,
        );
        let found = searcher.search(&by_key, &TopDocs::with_limit(1).order_by_score())?;
        let Some(&(_, address)) = found.first() else {
            return Ok(None);
        };
        let document: TantivyDocument = searcher.doc(address)?;
        let text = document
            .get_first(self.fields.text)
            .and_then(|value| value.as_str().map(str::to_owned));
        let words: Vec<String> = self.words(terms).into_iter().flatten().collect();
        let (Some(text), Some(mut analyzer)) = (text, self.analyzer()) else {
            return Err(TantivyError::SchemaError("no text".into()));
        };
        Ok(excerpt(&mut analyzer, &text, &words))
    }
}

fn excerpt(analyzer: &mut TextAnalyzer, text: &str, words: &[String]) -> Option<String> {
    // Start of a match, and which word it is.
    let mut places: Vec<(usize, usize)> = Vec::new();
    let mut stream = analyzer.token_stream(text);
    while places.len() < MAX_COMPARED && stream.advance() {
        let token = stream.token();
        let word = words.iter().position(|word| {
            token.text == *word
                || (word.chars().count() >= MIN_PREFIX && token.text.starts_with(word.as_str()))
        });
        places.extend(word.map(|word| (token.offset_from, word)));
    }
    let telling = |&(start, _): &(usize, usize)| {
        let mut near: Vec<usize> = places
            .iter()
            .filter(|(other, _)| (start..start + EXCERPT_LENGTH - EXCERPT_BEFORE).contains(other))
            .map(|&(_, word)| word)
            .collect();
        near.sort_unstable();
        near.dedup();
        near.len()
    };
    // The first of the best.
    let &(start, _) = places.iter().rev().max_by_key(|place| telling(place))?;
    let mut from = text.floor_char_boundary(start.saturating_sub(EXCERPT_BEFORE));
    if from > 0 {
        // Not in the middle of a word.
        let space = text[from..start].find(char::is_whitespace);
        from += space.unwrap_or(0);
    }
    let to = text.floor_char_boundary((from + EXCERPT_LENGTH).min(text.len()));
    let mut result = String::new();
    if from > 0 {
        result.push('…');
    }
    let line: Vec<&str> = text[from..to].split_whitespace().collect();
    result.push_str(&line.join(" "));
    if to < text.len() {
        result.push('…');
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(file_id: u64) -> Document {
        Document {
            file_id,
            created: 5,
            size: 10,
            modified: 7,
            slot: 0,
            generation: 0,
            extension: "txt".into(),
        }
    }

    fn query(terms: &[&str], excluded: &[&str]) -> Query {
        let owned = |words: &[&str]| words.iter().map(|&word| word.to_owned()).collect();
        Query {
            terms: owned(terms),
            excluded: owned(excluded),
            ..Query::default()
        }
    }

    #[test]
    fn finds_words_beginnings_and_phrases() {
        let dir = tempfile::tempdir().unwrap();
        let texts = Texts::open(dir.path()).unwrap();
        let mut writer = texts.writer().unwrap();
        for (id, text) in [
            (1, "The annual budgets were approved. Annual!"),
            (2, "budget meeting, not annual"),
            (3, "nothing"),
        ] {
            texts.put(&writer, &document(id), text).unwrap();
        }
        texts.commit(&mut writer).unwrap();
        let found = |terms: &[&str], excluded: &[&str]| {
            let found = texts.search(&query(terms, excluded), 10).unwrap();
            let mut ids: Vec<u64> = found.iter().map(|m| m.file_id).collect();
            ids.sort_unstable();
            ids
        };
        assert_eq!(found(&["budget"], &[]), [1, 2]);
        assert_eq!(found(&["annual budget"], &[]), [0; 0]);
        assert_eq!(found(&["annual budgets"], &[]), [1]);
        assert_eq!(found(&["annual", "budget"], &["meeting"]), [1]);
        assert_eq!(found(&["bu"], &[]), [0; 0]);
        assert_eq!(found(&["--"], &[]), [0; 0]);

        // A new version replaces the old one.
        texts.put(&writer, &document(2), "changed").unwrap();
        texts.remove(&writer, (1, 5));
        texts.commit(&mut writer).unwrap();
        texts.purge(&mut writer).unwrap();
        assert_eq!(found(&["budget"], &[]), [0; 0]);
        assert_eq!(found(&["changed"], &[]), [2]);
        let excerpt = texts.excerpt((2, 5), &["changed".into()]).unwrap();
        assert_eq!(excerpt.as_deref(), Some("changed"));
        assert_eq!(texts.excerpt((9, 5), &[]).unwrap(), None);
    }

    #[test]
    fn excerpts_show_the_words_together() {
        let dir = tempfile::tempdir().unwrap();
        let texts = Texts::open(dir.path()).unwrap();
        let mut analyzer = texts.analyzer().unwrap();
        let filler = "ä lorem ipsum ".repeat(40);
        let text = format!("budget {filler}\n\n the budget\tof March {filler}");
        let found = excerpt(&mut analyzer, &text, &["march".into(), "budget".into()]).unwrap();
        assert!(found.contains("the budget of March"), "{found}");
        assert!(found.starts_with('…') && found.ends_with('…'));
        assert!(found.len() < EXCERPT_LENGTH + 10);
        assert_eq!(excerpt(&mut analyzer, "abc", &["x".into()]), None);
    }
}
