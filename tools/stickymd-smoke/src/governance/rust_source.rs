//! Tokenization for source checks that need to skip comments and literals.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

// Keep literals indivisible so their contents do not contribute syntax tokens.
pub(crate) fn tokens(source: &str) -> Result<Vec<&str>, String> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(b"//") {
            i += bytes[i..]
                .iter()
                .position(|b| *b == b'\n')
                .unwrap_or(bytes.len() - i);
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            i += 2;
            let mut depth = 1;
            while i < bytes.len() && depth > 0 {
                if bytes[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if bytes[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth != 0 {
                return Err("unterminated block comment".into());
            }
            continue;
        }
        let start = i;
        if bytes[i] == b'\'' {
            let mut end = i + 1;
            if bytes.get(end) == Some(&b'\\') {
                end += 2;
                if bytes.get(end - 1) == Some(&b'u') && bytes.get(end) == Some(&b'{') {
                    end += source[end..].find('}').ok_or("unclosed char escape")? + 1;
                } else if bytes.get(end - 1) == Some(&b'x') {
                    end += 2;
                }
            } else if let Some(c) = source[end..].chars().next() {
                end += c.len_utf8();
            }
            if bytes.get(end) == Some(&b'\'') {
                i = end + 1;
                out.push(&source[start..i]);
                continue;
            }
        }
        let raw = i + usize::from(matches!(bytes[i], b'b' | b'c'));
        if bytes.get(raw) == Some(&b'r') {
            let mut quote = raw + 1;
            while bytes.get(quote) == Some(&b'#') {
                quote += 1;
            }
            if bytes.get(quote) == Some(&b'"') {
                let terminator = format!("\"{}", "#".repeat(quote - raw - 1));
                i = quote
                    + 1
                    + source[quote + 1..]
                        .find(&terminator)
                        .ok_or("unterminated raw string")?
                    + terminator.len();
                out.push(&source[start..i]);
                continue;
            }
        }
        if bytes[i] == b'"' {
            i += 1;
            loop {
                match bytes.get(i) {
                    Some(b'\\') => i += 2,
                    Some(b'"') => {
                        i += 1;
                        break;
                    }
                    Some(_) => i += 1,
                    None => return Err("unterminated string".into()),
                }
            }
        } else {
            // A word may hold non-ASCII letters; any other character is a token of its own.
            let rest = &source[i..];
            let word = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let first = rest.chars().next().ok_or("missing character")?;
            i += word.max(first.len_utf8());
        }
        out.push(&source[start..i]);
    }
    Ok(out)
}
