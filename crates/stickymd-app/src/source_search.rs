//! Pure literal search and single-pass replacement over canonical Source text.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-find-replace

use std::collections::VecDeque;
use std::ops::Range;

use crate::instruction::LiteralSearchOptions;

/// Engineering bound for retained navigation matches (2 MiB at 8 bytes each).
pub const MAX_RETAINED_MATCHES: usize = 262_144;

/// Compact UTF-8 byte range. Runtime note loading is bounded far below u32.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiteralMatch {
    start: u32,
    end: u32,
}

impl LiteralMatch {
    fn new(range: Range<usize>) -> Option<Self> {
        Some(Self {
            start: u32::try_from(range.start).ok()?,
            end: u32::try_from(range.end).ok()?,
        })
    }

    pub fn range(self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiteralMatches {
    pub ranges: Vec<LiteralMatch>,
    pub truncated: bool,
}

pub fn find_literal_matches(
    text: &str,
    query: &str,
    options: LiteralSearchOptions,
) -> LiteralMatches {
    if query.is_empty() {
        return LiteralMatches {
            ranges: Vec::new(),
            truncated: false,
        };
    }
    let mut ranges = Vec::new();
    let mut truncated = false;
    visit_matches(text, query, options, |range| {
        if ranges.len() == MAX_RETAINED_MATCHES {
            truncated = true;
            return false;
        }
        let Some(range) = LiteralMatch::new(range) else {
            truncated = true;
            return false;
        };
        ranges.push(range);
        true
    });
    LiteralMatches { ranges, truncated }
}

/// What Replace All wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiteralReplacement {
    /// From the first match's start to the last one's end: what `text` replaces. The text around
    /// it stays out of the undo entry, whose size is bounded.
    pub range: Range<usize>,
    pub text: String,
    pub count: usize,
    /// Where the caret `at` of the original text is afterwards; a caret inside a replaced match
    /// moves to the end of its replacement.
    pub caret: usize,
}

/// What Replace All would write is longer than `limit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplacementTooLong;

/// Builds Replace All output in one forward pass, following the caret at byte `at`. It gives up
/// once the output passes `limit` bytes: a long replacement for a short match can ask for more
/// memory than there is.
pub fn replace_all_literal(
    text: &str,
    query: &str,
    replacement: &str,
    options: LiteralSearchOptions,
    at: usize,
    limit: usize,
) -> Result<Option<LiteralReplacement>, ReplacementTooLong> {
    if query.is_empty() {
        return Ok(None);
    }
    // Keep only the output and the current source cursor. Retaining every range
    // would make Replace All consume O(match count) auxiliary memory on inputs
    // such as a long run of one-byte matches.
    let mut output = String::new();
    let mut start = 0;
    let mut copied = 0;
    let mut count = 0;
    let mut caret = None;
    visit_matches(text, query, options, |range| {
        if count == 0 {
            start = range.start;
            copied = start;
            // Before the first match nothing moves.
            caret = (at <= start).then_some(at);
        }
        // At or before this match's start, `at` lies in the text copied since the last match.
        if caret.is_none() && at <= range.start {
            caret = Some(start + output.len() + (at - copied));
        }
        output.push_str(&text[copied..range.start]);
        output.push_str(replacement);
        copied = range.end;
        if caret.is_none() && at <= range.end {
            caret = Some(start + output.len());
        }
        count += 1;
        output.len() <= limit
    });
    if count == 0 {
        return Ok(None);
    }
    if output.len() > limit {
        return Err(ReplacementTooLong);
    }
    let caret = caret.unwrap_or_else(|| start + output.len() + (at.min(text.len()) - copied));
    Ok(Some(LiteralReplacement {
        range: start..copied,
        text: output,
        count,
        caret,
    }))
}

pub fn literal_range_matches(
    text: &str,
    range: Range<usize>,
    query: &str,
    options: LiteralSearchOptions,
) -> bool {
    let Some(candidate) = text.get(range) else {
        return false;
    };
    if options.case_sensitive {
        candidate == query
    } else {
        candidate
            .chars()
            .flat_map(char::to_lowercase)
            .eq(query.chars().flat_map(char::to_lowercase))
    }
}

fn visit_matches(
    text: &str,
    query: &str,
    options: LiteralSearchOptions,
    mut visit: impl FnMut(Range<usize>) -> bool,
) {
    if options.case_sensitive {
        for (start, matched) in text.match_indices(query) {
            if !visit(start..start + matched.len()) {
                break;
            }
        }
        return;
    }

    if text.is_ascii() && query.is_ascii() {
        visit_ascii_case_insensitive(text, query, visit);
        return;
    }
    visit_unicode_case_insensitive(text, query, visit);
}

fn visit_ascii_case_insensitive(
    text: &str,
    query: &str,
    mut visit: impl FnMut(Range<usize>) -> bool,
) {
    let pattern = query
        .bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let prefix = kmp_prefix(&pattern);
    let mut matched = 0;
    for (index, byte) in text.bytes().enumerate() {
        let folded = byte.to_ascii_lowercase();
        while matched > 0 && pattern[matched] != folded {
            matched = prefix[matched - 1];
        }
        if pattern[matched] == folded {
            matched += 1;
        }
        if matched == pattern.len() {
            let end = index + 1;
            if !visit(end - pattern.len()..end) {
                return;
            }
            // Match `str::match_indices`: replacements never overlap.
            matched = 0;
        }
    }
}

fn visit_unicode_case_insensitive(
    text: &str,
    query: &str,
    mut visit: impl FnMut(Range<usize>) -> bool,
) {
    let pattern = query
        .chars()
        .flat_map(char::to_lowercase)
        .collect::<Vec<_>>();
    if pattern.is_empty() {
        return;
    }
    let prefix = kmp_prefix(&pattern);
    let mut matched = 0;
    // Only the last pattern-length tokens are needed to recover the source
    // start and reject matches beginning inside a lowercase expansion.
    let mut boundaries = VecDeque::with_capacity(pattern.len());
    for (source_start, character) in text.char_indices() {
        let source_end = source_start + character.len_utf8();
        let mut folded = character.to_lowercase().peekable();
        let mut first = true;
        while let Some(token) = folded.next() {
            let last = folded.peek().is_none();
            while matched > 0 && pattern[matched] != token {
                matched = prefix[matched - 1];
            }
            if pattern[matched] == token {
                matched += 1;
            }
            boundaries.push_back((source_start, first));
            if boundaries.len() > pattern.len() {
                boundaries.pop_front();
            }
            if matched == pattern.len() {
                let (match_start, starts_at_source_boundary) =
                    boundaries.front().copied().unwrap_or((source_start, false));
                if starts_at_source_boundary && last {
                    if !visit(match_start..source_end) {
                        return;
                    }
                    // Match `str::match_indices`: accepted source ranges do
                    // not overlap.
                    matched = 0;
                    boundaries.clear();
                } else {
                    // The folded token stream matched, but the source range
                    // began or ended inside a scalar's lowercase expansion.
                    // Preserve the KMP suffix: it may start at a later real
                    // source boundary and become the next valid match.
                    matched = prefix[matched - 1];
                }
            }
            first = false;
        }
    }
}

fn kmp_prefix<T: Eq>(pattern: &[T]) -> Vec<usize> {
    let mut prefix = vec![0; pattern.len()];
    let mut matched = 0;
    for index in 1..pattern.len() {
        while matched > 0 && pattern[index] != pattern[matched] {
            matched = prefix[matched - 1];
        }
        if pattern[index] == pattern[matched] {
            matched += 1;
        }
        prefix[index] = matched;
    }
    prefix
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn literal_search_handles_unicode_case_and_char_boundaries() {
        let matches = find_literal_matches(
            "Rust RUST rust 中文中",
            "rust",
            LiteralSearchOptions {
                case_sensitive: false,
            },
        );
        assert_eq!(matches.ranges.len(), 3);
        assert!(
            matches
                .ranges
                .iter()
                .all(|range| text_boundary("Rust RUST rust 中文中", range.range()))
        );
        assert_eq!(
            find_literal_matches(
                "Ä ä A",
                "ä",
                LiteralSearchOptions {
                    case_sensitive: false,
                }
            )
            .ranges
            .len(),
            2
        );
    }

    #[test]
    fn replace_all_is_one_linear_projection_and_preserves_unmatched_bytes() {
        // The caret follows its place: byte `at` of the text and byte `caret` of the output.
        for (at, caret) in [(0, 0), (1, 1), (4, 5), (7, 5), (8, 6), (14, 10), (15, 11)] {
            let replaced = replace_all_literal(
                "a中文a中文a",
                "中文",
                "🙂",
                LiteralSearchOptions::default(),
                at,
                usize::MAX,
            )
            .unwrap()
            .unwrap();
            assert_eq!(replaced.range, 1..14, "the unmatched ends are not replaced");
            assert_eq!(replaced.text, "🙂a🙂");
            assert_eq!(replaced.count, 2);
            assert_eq!(replaced.caret, caret, "caret from byte {at}");
        }
    }

    #[test]
    fn lowercase_expansion_never_creates_a_mid_codepoint_source_range() {
        let matches = find_literal_matches(
            "İ i",
            "i",
            LiteralSearchOptions {
                case_sensitive: false,
            },
        );
        assert_eq!(matches.ranges.len(), 1);
        assert_eq!(matches.ranges[0].range(), "İ ".len().."İ i".len());
    }

    #[test]
    fn invalid_expansion_match_does_not_hide_later_boundary_aligned_match() {
        let combining_dot = '\u{307}';
        let text = format!("İc{combining_dot}c{combining_dot}");
        let query = format!("{combining_dot}c{combining_dot}");

        let matches = find_literal_matches(
            &text,
            &query,
            LiteralSearchOptions {
                case_sensitive: false,
            },
        );

        let expected_start = "İc".len();
        assert_eq!(
            matches
                .ranges
                .iter()
                .map(|value| value.range())
                .collect::<Vec<_>>(),
            vec![expected_start..text.len()]
        );
    }

    #[test]
    fn replace_all_does_not_require_retaining_match_ranges() {
        let source = "a".repeat(100_000);
        let replace = |replacement: &str, limit| {
            let options = LiteralSearchOptions::default();
            replace_all_literal(&source, "a", replacement, options, 0, limit)
        };
        // 6.4 GB if it were written out.
        let long = "b".repeat(64 * 1024);
        assert_eq!(replace(&long, 1 << 20), Err(ReplacementTooLong));
        assert_eq!(replace("bb", 199_999), Err(ReplacementTooLong));
        let replaced = replace("bb", 200_000).unwrap().unwrap();
        assert_eq!(replaced.count, 100_000);
        assert_eq!(replaced.text.len(), 200_000);
        assert!(replaced.text.bytes().all(|byte| byte == b'b'));
    }

    #[test]
    #[ignore = "Release-only one MiB literal-search performance receipt"]
    fn phase14_one_mib_unicode_case_insensitive_search_p95_is_bounded() {
        let line = "中文 Rust 🙂 combining e\u{301} line\n";
        let mut source = String::with_capacity(1024 * 1024 + line.len());
        while source.len() < 1024 * 1024 {
            source.push_str(line);
        }
        let options = LiteralSearchOptions {
            case_sensitive: false,
        };
        for _ in 0..3 {
            std::hint::black_box(find_literal_matches(&source, "RUST", options));
        }
        let mut samples = Vec::with_capacity(30);
        for _ in 0..30 {
            let started = Instant::now();
            let matches = find_literal_matches(&source, "RUST", options);
            assert!(!matches.ranges.is_empty());
            samples.push(started.elapsed());
        }
        samples.sort_unstable();
        let median = samples[samples.len() / 2];
        let p95 = samples[samples.len() * 95 / 100];
        let max = samples[samples.len() - 1];
        eprintln!("phase14 literal-search 1MiB median={median:?} p95={p95:?} max={max:?}");
        assert!(p95.as_millis() < 50, "1 MiB search p95 {p95:?} >= 50 ms");
    }

    fn text_boundary(text: &str, range: Range<usize>) -> bool {
        text.is_char_boundary(range.start) && text.is_char_boundary(range.end)
    }
}
