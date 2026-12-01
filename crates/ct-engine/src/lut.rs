//! Reads `.cube` color lookup tables, the plain text format most grading tools export.
//!
//! A file holds keyword lines (`TITLE`, `LUT_3D_SIZE`, `DOMAIN_MIN`, `DOMAIN_MAX`),
//! comments starting with `#`, and one line of three numbers per table entry, red
//! varying fastest, then green, then blue.

use std::path::Path;

/// Largest table edge accepted: 65³ entries is what grading tools export at most, and
/// it keeps the texture small.
pub const MAX_LUT_SIZE: u32 = 65;

/// A 3D color lookup table.
#[derive(Debug, Clone, PartialEq)]
pub struct CubeLut {
    pub title: Option<String>,
    /// Entries per edge.
    pub size: u32,
    /// Input range mapped onto the table.
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    /// `size`³ output colors, red varying fastest, then green, then blue.
    pub table: Vec<[f32; 3]>,
}

/// Why a LUT file cannot be used.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LutError {
    #[error("file not found")]
    NotFound,
    #[error("cannot read the file: {0}")]
    Io(String),
    #[error("1D LUTs are not supported")]
    OneDimensional,
    #[error("LUT_3D_SIZE is missing")]
    MissingSize,
    #[error("LUT size {0} is larger than {MAX_LUT_SIZE}")]
    TooLarge(u32),
    #[error("LUT size {0} is smaller than 2")]
    TooSmall(u32),
    #[error("line {line} cannot be read")]
    Syntax { line: usize },
    #[error("{found} table entries instead of {expected}")]
    WrongCount { expected: usize, found: usize },
    #[error("DOMAIN_MIN is not below DOMAIN_MAX")]
    BadDomain,
}

/// Reads and parses the `.cube` file at `path`.
pub fn load(path: &Path) -> Result<CubeLut, LutError> {
    let text = std::fs::read_to_string(path).map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => LutError::NotFound,
        _ => LutError::Io(err.to_string()),
    })?;
    parse(&text)
}

/// Parses the text of a `.cube` file.
pub fn parse(text: &str) -> Result<CubeLut, LutError> {
    let mut title = None;
    let mut size = None;
    let mut domain_min = [0.0; 3];
    let mut domain_max = [1.0; 3];
    let mut table = Vec::new();
    let limit = (MAX_LUT_SIZE as usize).pow(3);
    for (index, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = index + 1;
        let raw = raw.trim();
        if let Some(rest) = raw.strip_prefix("TITLE") {
            title = Some(rest.trim().trim_matches('"').to_owned());
            continue;
        }
        // Comments may also follow a value.
        let content = raw.split('#').next().unwrap_or_default().trim();
        let mut tokens = content.split_whitespace();
        let Some(first) = tokens.next() else {
            continue;
        };
        let numbers = |tokens: std::str::SplitWhitespace<'_>| -> Result<Vec<f32>, LutError> {
            tokens
                .map(|t| t.parse::<f32>().ok().filter(|v| v.is_finite()))
                .collect::<Option<Vec<f32>>>()
                .ok_or(LutError::Syntax { line })
        };
        let triple = |values: Vec<f32>| -> Result<[f32; 3], LutError> {
            <[f32; 3]>::try_from(values).map_err(|_| LutError::Syntax { line })
        };
        match first {
            "LUT_3D_SIZE" => {
                let n: u32 = tokens
                    .next()
                    .and_then(|t| t.parse().ok())
                    .ok_or(LutError::Syntax { line })?;
                if n > MAX_LUT_SIZE {
                    return Err(LutError::TooLarge(n));
                }
                if n < 2 {
                    return Err(LutError::TooSmall(n));
                }
                size = Some(n);
            }
            "LUT_1D_SIZE" | "LUT_1D_INPUT_RANGE" => return Err(LutError::OneDimensional),
            "DOMAIN_MIN" => domain_min = triple(numbers(tokens)?)?,
            "DOMAIN_MAX" => domain_max = triple(numbers(tokens)?)?,
            "LUT_3D_INPUT_RANGE" => {
                let [lo, hi] = <[f32; 2]>::try_from(numbers(tokens)?)
                    .map_err(|_| LutError::Syntax { line })?;
                domain_min = [lo; 3];
                domain_max = [hi; 3];
            }
            // Other keywords (tool-specific extensions) do not change the table.
            keyword if keyword.starts_with(|c: char| c.is_ascii_alphabetic()) => {}
            _ => {
                let values = numbers(content.split_whitespace())?;
                table.push(triple(values)?);
                if table.len() > limit {
                    return Err(LutError::WrongCount {
                        expected: size.map_or(limit, |n| (n as usize).pow(3)),
                        found: table.len(),
                    });
                }
            }
        }
    }
    let size = size.ok_or(LutError::MissingSize)?;
    let expected = (size as usize).pow(3);
    if table.len() != expected {
        return Err(LutError::WrongCount {
            expected,
            found: table.len(),
        });
    }
    if (0..3).any(|i| domain_min[i] >= domain_max[i]) {
        return Err(LutError::BadDomain);
    }
    Ok(CubeLut {
        title,
        size,
        domain_min,
        domain_max,
        table,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of an identity table of `n`³ entries.
    fn identity(n: usize) -> String {
        let mut text = format!("LUT_3D_SIZE {n}\n");
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    let v = |i: usize| i as f32 / (n - 1) as f32;
                    text += &format!("{} {} {}\n", v(r), v(g), v(b));
                }
            }
        }
        text
    }

    #[test]
    fn a_small_table_with_title_comments_and_domain() {
        let text = "\u{feff}# made by hand\n\
            TITLE \"Warm look\"\n\
            \n\
            LUT_3D_SIZE 2\n\
            DOMAIN_MIN 0 0 0\n\
            DOMAIN_MAX 1 1 2\n\
            0 0 0\n\
            1 0 0 # red\n\
            0 1 0\n\
            1 1 0\n\
            0 0 1\n\
            1.0e0 0 1\n\
            0 1 1\n\
            1 1 1\n";
        let lut = parse(text).unwrap();
        assert_eq!(lut.title.as_deref(), Some("Warm look"));
        assert_eq!(lut.size, 2);
        assert_eq!(lut.domain_max, [1.0, 1.0, 2.0]);
        assert_eq!(lut.table.len(), 8);
        // Red varies fastest.
        assert_eq!(lut.table[1], [1.0, 0.0, 0.0]);
        assert_eq!(lut.table[5], [1.0, 0.0, 1.0]);
    }

    #[test]
    fn data_lines_are_counted() {
        let lut = parse(&identity(17)).unwrap();
        assert_eq!(lut.table.len(), 17 * 17 * 17);
        assert_eq!(lut.table[16], [1.0, 0.0, 0.0]);
        assert_eq!(lut.table[17 * 17], [0.0, 0.0, 1.0 / 16.0]);
        assert_eq!(lut.domain_min, [0.0; 3]);

        let short = identity(3).lines().take(20).collect::<Vec<_>>().join("\n");
        assert_eq!(
            parse(&short),
            Err(LutError::WrongCount {
                expected: 27,
                found: 19
            })
        );
    }

    #[test]
    fn unsupported_tables_are_rejected_clearly() {
        assert_eq!(
            parse("LUT_1D_SIZE 1024\n0 0 0\n"),
            Err(LutError::OneDimensional)
        );
        assert_eq!(parse("LUT_3D_SIZE 129\n"), Err(LutError::TooLarge(129)));
        assert_eq!(parse("LUT_3D_SIZE 1\n0 0 0\n"), Err(LutError::TooSmall(1)));
        assert_eq!(parse("TITLE \"x\"\n0 0 0\n"), Err(LutError::MissingSize));
        assert_eq!(parse(""), Err(LutError::MissingSize));
        assert_eq!(
            parse("LUT_3D_SIZE 2\n0 0 0\n0 zero 0\n"),
            Err(LutError::Syntax { line: 3 })
        );
        assert_eq!(
            parse("LUT_3D_SIZE 2\n0 0\n"),
            Err(LutError::Syntax { line: 2 })
        );
        assert_eq!(
            parse("LUT_3D_SIZE two\n"),
            Err(LutError::Syntax { line: 1 })
        );
        let mut text = identity(2);
        text = text.replace("LUT_3D_SIZE 2\n", "LUT_3D_SIZE 2\nDOMAIN_MIN 0 1 0\n");
        assert_eq!(parse(&text), Err(LutError::BadDomain));
    }

    #[test]
    fn input_range_and_unknown_keywords() {
        let text = identity(2).replace(
            "LUT_3D_SIZE 2\n",
            "LUT_3D_SIZE 2\nLUT_3D_INPUT_RANGE -0.5 1.5\nLUT_IN_VIDEO_RANGE\n",
        );
        let lut = parse(&text).unwrap();
        assert_eq!(lut.domain_min, [-0.5; 3]);
        assert_eq!(lut.domain_max, [1.5; 3]);
    }

    #[test]
    fn missing_files_are_reported() {
        let path = std::env::temp_dir().join("ct-no-such-file.cube");
        assert_eq!(load(&path), Err(LutError::NotFound));
    }
}
