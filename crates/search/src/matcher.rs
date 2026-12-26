use memchr::memmem::Finder;

/// Words shorter than this are too easily "similar" to anything.
const MIN_SIMILAR_LENGTH: usize = 4;

struct Term {
    finder: Finder<'static>,
    text: String,
    chars: Vec<char>,
    /// Parts of the word, at least one of which survives a small mistake.
    pieces: Vec<Finder<'static>>,
    distance: usize,
}

/// Compares lowercase names with the text of one query.
pub struct Matcher {
    terms: Vec<Term>,
    excluded: Vec<Finder<'static>>,
    phrase: String,
}

fn finder(text: &str) -> Finder<'static> {
    Finder::new(text).into_owned()
}

/// Two swapped letters can damage two pieces, so `distance` mistakes leave
/// one of `2 * distance + 1` pieces intact.
fn pieces(chars: &[char], distance: usize) -> Vec<Finder<'static>> {
    let count = 2 * distance + 1;
    (0..count)
        .map(|i| {
            let part = &chars[i * chars.len() / count..(i + 1) * chars.len() / count];
            finder(&part.iter().collect::<String>())
        })
        .collect()
}

impl Matcher {
    pub fn new(terms: &[String], excluded: &[String]) -> Self {
        let terms = terms
            .iter()
            .map(|text| {
                let chars: Vec<char> = text.chars().collect();
                let distance = match chars.len() {
                    0..MIN_SIMILAR_LENGTH => 0,
                    4..=9 => 1,
                    _ => 2,
                };
                Term {
                    finder: finder(text),
                    pieces: pieces(&chars, distance),
                    chars,
                    distance,
                    text: text.clone(),
                }
            })
            .collect::<Vec<_>>();
        Self {
            phrase: terms
                .iter()
                .map(|t| t.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            terms,
            excluded: excluded.iter().map(|text| finder(text)).collect(),
        }
    }

    /// Whether a second look for misspelled names can find anything new.
    pub fn can_be_similar(&self) -> bool {
        self.terms.iter().any(|term| term.distance > 0)
    }

    pub fn is_excluded(&self, name: &str) -> bool {
        self.excluded
            .iter()
            .any(|text| text.find(name.as_bytes()).is_some())
    }

    /// Zero is the best match: the whole name, its beginning, whole words,
    /// then any part.
    pub fn rank(&self, name: &str) -> Option<u8> {
        if !self
            .terms
            .iter()
            .all(|term| term.finder.find(name.as_bytes()).is_some())
            || self.is_excluded(name)
        {
            return None;
        }
        if self.terms.is_empty() {
            // Every name begins with no words, which says nothing about it.
            return Some(0);
        }
        if let Some(rest) = name.strip_prefix(&self.phrase) {
            let whole = rest.is_empty() || (rest.starts_with('.') && !rest[1..].contains('.'));
            return Some(if whole { 0 } else { 1 });
        }
        let words = self
            .terms
            .iter()
            .all(|term| starts_word(name, &term.finder));
        Some(if words { 2 } else { 3 })
    }

    /// Every term occurs, or a word in the name differs from it by a typo.
    pub fn is_similar(&self, name: &str) -> bool {
        self.terms.iter().all(|term| similar(name, term)) && !self.is_excluded(name)
    }
}

fn starts_word(name: &str, finder: &Finder) -> bool {
    finder.find_iter(name.as_bytes()).any(|at| {
        name[..at]
            .chars()
            .next_back()
            .is_none_or(|before| !before.is_alphanumeric())
    })
}

fn similar(name: &str, term: &Term) -> bool {
    if term.finder.find(name.as_bytes()).is_some() {
        return true;
    }
    if term.distance == 0
        || !term
            .pieces
            .iter()
            .any(|piece| piece.find(name.as_bytes()).is_some())
    {
        return false;
    }
    name.split(|c: char| !c.is_alphanumeric())
        .any(|word| within(word, &term.chars, term.distance))
}

/// Whether `limit` insertions, deletions, substitutions or swaps of
/// neighbouring letters turn one word into the other.
fn within(word: &str, term: &[char], limit: usize) -> bool {
    let word: Vec<char> = word.chars().take(term.len() + limit + 1).collect();
    if word.len().abs_diff(term.len()) > limit {
        return false;
    }
    let mut before: Vec<usize> = Vec::new();
    let mut previous: Vec<usize> = (0..=term.len()).collect();
    for i in 1..=word.len() {
        let mut row = vec![i; term.len() + 1];
        for j in 1..=term.len() {
            let changed = usize::from(word[i - 1] != term[j - 1]);
            row[j] = (previous[j] + 1)
                .min(row[j - 1] + 1)
                .min(previous[j - 1] + changed);
            if i > 1 && j > 1 && word[i - 1] == term[j - 2] && word[i - 2] == term[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        if row.iter().min().is_some_and(|&best| best > limit) {
            return false;
        }
        before = std::mem::replace(&mut previous, row);
    }
    previous[term.len()] <= limit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher(terms: &[&str], excluded: &[&str]) -> Matcher {
        let own = |words: &[&str]| words.iter().map(|&w| w.to_owned()).collect::<Vec<_>>();
        Matcher::new(&own(terms), &own(excluded))
    }

    #[test]
    fn ranks_whole_names_before_beginnings_words_and_parts() {
        let find = matcher(&["report"], &[]);
        assert_eq!(find.rank("report.pdf"), Some(0));
        assert_eq!(find.rank("report"), Some(0));
        assert_eq!(find.rank("report 2.pdf"), Some(1));
        assert_eq!(find.rank("annual_report.pdf"), Some(2));
        assert_eq!(find.rank("nonreported.pdf"), Some(3));
        assert_eq!(find.rank("repot.pdf"), None);
    }

    #[test]
    fn without_words_no_name_is_better_than_another() {
        let find = matcher(&[], &["draft"]);
        assert_eq!(find.rank(".cargo-ok"), find.rank("report.pdf"));
        assert_eq!(find.rank("notes"), find.rank("report.final.pdf"));
        assert_eq!(find.rank("draft.pdf"), None);
    }

    #[test]
    fn terms_match_in_any_order_and_exclusions_win() {
        let find = matcher(&["2026", "budget"], &["draft"]);
        assert_eq!(find.rank("budget-2026.xlsx"), Some(2));
        assert_eq!(find.rank("budget-2026-draft.xlsx"), None);
        assert_eq!(find.rank("budget.xlsx"), None);
    }

    #[test]
    fn finds_names_with_small_mistakes() {
        let similar = |term: &str, name: &str| matcher(&[term], &[]).is_similar(name);
        assert!(similar("invioce", "invoice 12.pdf"), "swapped letters");
        assert!(similar("recieve", "receive.txt"));
        assert!(similar("budgt", "budget.xlsx"), "missing letter");
        assert!(similar("presentatoin", "final presentation.pptx"));
        assert!(!similar("cat", "car.jpg"), "short words must match");
        assert!(!similar("invoice", "voyage.pdf"));
    }

    /// The quick check must never hide a name the real comparison accepts.
    #[test]
    fn every_single_mistake_passes_the_quick_check() {
        let term: Vec<char> = "mountain".chars().collect();
        let find = matcher(&["mountain"], &[]);
        let text = |chars: Vec<char>| chars.into_iter().collect::<String>();
        for i in 0..term.len() {
            let mut removed = term.clone();
            removed.remove(i);
            assert!(find.is_similar(&text(removed)));
            let mut changed = term.clone();
            changed[i] = 'x';
            assert!(find.is_similar(&text(changed)));
            let mut inserted = term.clone();
            inserted.insert(i, 'x');
            assert!(find.is_similar(&text(inserted)));
            if i > 0 {
                let mut swapped = term.clone();
                swapped.swap(i - 1, i);
                assert!(find.is_similar(&text(swapped)));
            }
        }
    }

    #[test]
    fn handles_names_in_any_script() {
        assert_eq!(
            matcher(&["écran"], &[]).rank("capture d’écran.png"),
            Some(2)
        );
        assert_eq!(matcher(&["報告"], &[]).rank("年次報告.pdf"), Some(3));
        assert!(matcher(&["докумнт"], &[]).is_similar("документ 1.docx"));
    }
}
