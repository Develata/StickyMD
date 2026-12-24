//! The file a relative link or image destination names, decoded the same way on every host.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#preview-link-safety

use super::model::LinkKind;
use super::parser::{classify_link, decode_destination};

/// A link whose decoded text is not a relative file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefusedLinkPath;

/// Decodes a local destination. One that cannot be decoded (an invalid escape, or bytes that are
/// not UTF-8) is taken literally, so that a name like `100%.png` still works.
pub fn decode_local_path(destination: &str) -> String {
    decode_destination(destination).unwrap_or_else(|_| destination.to_owned())
}

/// The path a relative link names, or `None` when it names no file: a fragment alone, or nothing.
///
/// The fragment is cut off before decoding, so an escaped `#` stays in the name; a `?` is part of
/// the name. The decoded text is what the system is given, so it is what has to pass: it must still
/// classify as relative, and hold no NUL, where a system call would cut it short.
pub fn relative_link_path(destination: &str) -> Result<Option<String>, RefusedLinkPath> {
    let destination = destination.trim();
    let path = destination
        .split_once('#')
        .map_or(destination, |(path, _)| path);
    if path.is_empty() {
        return Ok(None);
    }
    let decoded = decode_local_path(path);
    if decoded.contains('\0') || classify_link(&decoded) != LinkKind::Relative {
        return Err(RefusedLinkPath);
    }
    Ok(Some(decoded))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opens(destination: &str, path: &str) {
        assert_eq!(
            relative_link_path(destination),
            Ok(Some(path.to_owned())),
            "{destination:?}"
        );
    }

    #[test]
    fn percent_escapes_are_decoded() {
        opens("my%20file.pdf", "my file.pdf");
        opens(" %E6%95%B0%E5%AD%A6.pdf ", "数学.pdf");
        // A name that holds `%20` itself is written with its percent escaped.
        opens("a%2520b.txt", "a%20b.txt");
        opens("dir%2Fa.txt", "dir/a.txt");
        opens("..%2F..%2Fa.txt", "../../a.txt");
        opens("../shared/a.txt", "../shared/a.txt");
    }

    #[test]
    fn a_destination_that_cannot_be_decoded_is_literal() {
        opens("100%.txt", "100%.txt");
        opens("a%zz%20.txt", "a%zz%20.txt");
        opens("%FF%20.txt", "%FF%20.txt");
    }

    #[test]
    fn the_fragment_is_dropped_and_an_escaped_hash_or_a_query_is_part_of_the_name() {
        opens("a.pdf#page=2", "a.pdf");
        opens("a%20b.md#%E4%B8%80#x", "a b.md");
        opens("c%23.txt", "c#.txt");
        opens("a.txt?v=1#top", "a.txt?v=1");
        opens("a%3Fb.txt", "a?b.txt");
    }

    #[test]
    fn a_fragment_alone_names_no_file() {
        for destination in ["#一节", " #a ", "#", ""] {
            assert_eq!(relative_link_path(destination), Ok(None), "{destination:?}");
        }
    }

    /// Escapes must not turn a relative link into what the raw text would have been refused as,
    /// or cut the name short where the system reads it up to a NUL.
    #[test]
    fn what_the_decoded_text_may_not_be_is_refused() {
        for destination in [
            "javascript%3Aalert(1)",
            "https%3A//example.com",
            "c%3Aa.exe",
            "a.exe%00.txt",
        ] {
            assert_eq!(
                relative_link_path(destination),
                Err(RefusedLinkPath),
                "{destination:?}"
            );
        }
        opens("./a%3Ab.txt", "./a:b.txt");
        opens("dir/12%3A30.txt", "dir/12:30.txt");
    }
}
