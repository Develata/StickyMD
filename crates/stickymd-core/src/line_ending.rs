//! Line-ending style recorded for a document on disk.
//!
//! plan_ref: docs/plan/05_document_persistence.md#text-encoding-newlines
//!
//! Internal text is always UTF-8 + `\n`; conversion to the recorded style
//! happens only at save time. Detection follows the persistence contract:
//! majority wins, and a tie, including a body without line breaks, resolves to
//! the host's first-creation style (CRLF on Windows, LF on macOS).

use std::fmt;

/// Line ending style recorded for a document on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEnding {
    /// Windows default; the Windows host's first-creation style.
    #[default]
    Crlf,
    Lf,
}

impl LineEnding {
    /// The on-disk byte sequence for a single line break.
    pub const fn as_str(self) -> &'static str {
        match self {
            LineEnding::Crlf => "\r\n",
            LineEnding::Lf => "\n",
        }
    }

    /// Detect the dominant line ending of a document body. Equal counts, including
    /// none, resolve to `new_note`, the host's first-creation style (plan 05).
    pub fn detect(text: &str, new_note: LineEnding) -> Self {
        let mut crlf = 0usize;
        let mut lf = 0usize;
        let bytes = text.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'\n' {
                if i > 0 && bytes[i - 1] == b'\r' {
                    crlf += 1;
                } else {
                    lf += 1;
                }
            }
            i += 1;
        }
        match lf.cmp(&crlf) {
            std::cmp::Ordering::Greater => LineEnding::Lf,
            std::cmp::Ordering::Less => LineEnding::Crlf,
            std::cmp::Ordering::Equal => new_note,
        }
    }

    /// Normalize CRLF to the internal `\n` form while preserving isolated CR.
    ///
    /// Isolated carriage returns are user content, not line-ending evidence.
    pub fn to_internal(text: &str) -> String {
        text.replace("\r\n", "\n")
    }

    /// The length [`Self::apply`] gives the text that `pieces` make when joined.
    pub fn applied_len<'a>(self, pieces: impl IntoIterator<Item = &'a str>) -> usize {
        let mut length = 0;
        let mut after_cr = false;
        for piece in pieces.into_iter().filter(|piece| !piece.is_empty()) {
            let added = match self {
                Self::Crlf => piece.bytes().filter(|byte| *byte == b'\n').count(),
                // A `\r\n` that two pieces share is in neither of them.
                Self::Lf => {
                    piece.matches("\r\n").count() + usize::from(after_cr && piece.starts_with('\n'))
                }
            };
            length += piece.len() + added;
            after_cr = piece.ends_with('\r');
        }
        length
    }

    /// Convert internal `\n`-normalized text to this line ending style.
    ///
    /// A `\n` that follows a `\r` of the text is written as CRLF in both styles: LF style would
    /// leave the two bytes of a CRLF behind, and the next decode would take the `\r` for part of
    /// the line break. So `to_internal` of the result is always `normalized` again, although an
    /// LF file with many such lines may be detected as CRLF next time.
    pub fn apply(self, normalized: &str) -> String {
        let bytes = normalized.as_bytes();
        let mut output = String::with_capacity(self.applied_len([normalized]));
        let mut segment = 0usize;
        for (index, byte) in bytes.iter().enumerate() {
            if *byte != b'\n' {
                continue;
            }
            // Canonical text uses `\n` as its only line-break token. A `\r`
            // immediately before it is still ordinary user content and must
            // not be consumed as if this were an unnormalized durable CRLF.
            output.push_str(&normalized[segment..index]);
            let after_body_cr = index > 0 && bytes[index - 1] == b'\r';
            output.push_str(if after_body_cr {
                LineEnding::Crlf.as_str()
            } else {
                self.as_str()
            });
            segment = index + 1;
        }
        output.push_str(&normalized[segment..]);
        output
    }
}

impl fmt::Display for LineEnding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            LineEnding::Crlf => "crlf",
            LineEnding::Lf => "lf",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_applied_length_is_the_length_of_what_is_written_however_the_text_is_cut() {
        let text = "a\nb\r\nc\r\r\n\n中\r";
        for style in [LineEnding::Lf, LineEnding::Crlf] {
            let written = style.apply(text).len();
            let cuts: Vec<_> = (0..=text.len())
                .filter(|at| text.is_char_boundary(*at))
                .collect();
            for &first in &cuts {
                for &second in cuts.iter().filter(|second| **second >= first) {
                    let pieces = [&text[..first], &text[first..second], &text[second..]];
                    assert_eq!(style.applied_len(pieces), written, "{style} {pieces:?}");
                }
            }
        }
    }

    #[test]
    fn line_ending_detection_majority_wins() {
        for new_note in [LineEnding::Crlf, LineEnding::Lf] {
            assert_eq!(
                LineEnding::detect("a\r\nb\r\nc\n", new_note),
                LineEnding::Crlf
            );
            assert_eq!(LineEnding::detect("a\nb\nc\r\n", new_note), LineEnding::Lf);
            // Equal counts, including none, -> the host's first-creation style.
            assert_eq!(LineEnding::detect("a\r\nb\n", new_note), new_note);
            assert_eq!(LineEnding::detect("no newlines", new_note), new_note);
            assert_eq!(LineEnding::detect("", new_note), new_note);
            // An isolated carriage return is content, not evidence.
            assert_eq!(LineEnding::detect("a\rb", new_note), new_note);
        }
    }

    #[test]
    fn line_ending_roundtrip() {
        let text = "line1\nline2\n";
        assert_eq!(LineEnding::Crlf.apply(text), "line1\r\nline2\r\n");
        assert_eq!(LineEnding::Lf.apply(text), "line1\nline2\n");
        // `apply` receives canonical text. An adjacent carriage return is content, so its line
        // break is written as CRLF to keep the two apart on disk.
        assert_eq!(LineEnding::Lf.apply("a\r\nb\n"), "a\r\r\nb\n");
    }

    #[test]
    fn to_internal_preserves_isolated_carriage_return() {
        assert_eq!(LineEnding::to_internal("a\r\nb\rc\n"), "a\nb\rc\n");
    }

    #[test]
    fn adjacent_newline_does_not_consume_an_isolated_carriage_return() {
        let runtime = "a\r\nb";
        assert_eq!(LineEnding::Lf.apply(runtime), "a\r\r\nb");
        assert_eq!(LineEnding::Crlf.apply(runtime), "a\r\r\nb");
    }
}
