//! String grammars of the manifest schema, as plain byte checks.

#[derive(Clone, Copy)]
pub enum Token {
    Id,
    Revision,
    Path,
    Language,
    Feature,
    Namespace,
    Reason,
    Sha256,
    DateTime,
    Version,
    /// `#RRGGBB`.
    Color,
    /// A value of a feature-gated extensible field with its longest length.
    Open(usize),
}

pub(super) fn valid(token: Token, s: &str) -> bool {
    match token {
        Token::Color => {
            s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
        }
        Token::Open(longest) => {
            (1..=longest).contains(&s.len())
                && s.as_bytes()[0].is_ascii_lowercase()
                && s.bytes().all(|b| b.is_ascii_alphanumeric())
        }
        Token::Id | Token::Revision => {
            (1..=128).contains(&s.len())
                && s.bytes().all(|b| {
                    b.is_ascii_alphanumeric()
                        || b"_-".contains(&b)
                        || matches!(token, Token::Revision) && b".:".contains(&b)
                })
        }
        Token::Path => {
            s.len() <= 255
                && (1..=8).contains(&s.split('/').count())
                && s.split('/').all(|part| {
                    (1..=64).contains(&part.len())
                        && !part.starts_with('.')
                        && !part.ends_with('.')
                        && part
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                })
        }
        Token::Language => {
            let mut parts = s.split('-');
            let first = parts.next().unwrap_or_default();
            let rest: Vec<_> = parts.collect();
            (2..=3).contains(&first.len())
                && first.bytes().all(|b| b.is_ascii_alphabetic())
                && rest.len() <= 7
                && rest.iter().all(|part| {
                    (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
                })
        }
        Token::Feature | Token::Namespace => {
            let parts: Vec<_> = s.split('.').collect();
            let namespace = matches!(token, Token::Namespace);
            (if namespace { 2..=8 } else { 1..=4 }).contains(&parts.len())
                && parts.iter().enumerate().all(|(i, part)| {
                    (1..=32).contains(&part.len())
                        && part.as_bytes()[0].is_ascii_lowercase()
                        && part.bytes().all(|b| {
                            if namespace {
                                b.is_ascii_lowercase() || b.is_ascii_digit() || i > 0 && b == b'-'
                            } else {
                                b.is_ascii_alphanumeric()
                            }
                        })
                })
        }
        Token::Reason => {
            (1..=32).contains(&s.len())
                && s.as_bytes()[0].is_ascii_lowercase()
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        }
        Token::Sha256 => {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }
        Token::Version => s.strip_prefix("1.").is_some_and(|minor| {
            minor == "0"
                || (1..=4).contains(&minor.len())
                    && !minor.starts_with('0')
                    && minor.bytes().all(|b| b.is_ascii_digit())
        }),
        Token::DateTime => date_shape(s),
    }
}

fn date_shape(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 20 {
        return false;
    }
    for (i, &b) in bytes[..19].iter().enumerate() {
        let expected = match i {
            4 | 7 => Some(b'-'),
            10 => Some(b'T'),
            13 | 16 => Some(b':'),
            _ => None,
        };
        if expected.map_or(!b.is_ascii_digit(), |e| b != e) {
            return false;
        }
    }
    let mut rest = &s[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let count = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&count) {
            return false;
        }
        rest = &fraction[count..];
    }
    rest == "Z"
        || rest.len() == 6
            && matches!(rest.as_bytes()[0], b'+' | b'-')
            && rest.as_bytes()[3] == b':'
            && rest
                .bytes()
                .enumerate()
                .all(|(i, b)| i == 0 || i == 3 || b.is_ascii_digit())
}
