//! Subtitle files written by other tools are often UTF-16 or use a legacy Windows
//! code page instead of UTF-8.

/// Decodes subtitle file bytes before parsing: UTF-16 with a byte-order mark,
/// UTF-8 with or without BOM, otherwise a legacy single-byte Windows code page.
/// Mostly valid UTF-8 with a few stray bytes stays UTF-8 and shows U+FFFD only for
/// those bytes. Windows-1251 is used when Cyrillic words dominate, Windows-1252
/// otherwise. A UTF-16 byte-order mark is kept as U+FEFF, which the parser skips.
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, u16::from_be_bytes);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    // One appended legacy line or a file cut off inside a character must not turn
    // every correct character into mojibake.
    if mostly_utf8(bytes) {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let decode = if cyrillic(bytes) {
        windows_1251
    } else {
        windows_1252
    };
    bytes.iter().map(|byte| decode(*byte)).collect()
}

/// Whether the bytes declare UTF-8 with a byte-order mark or hold at least as many
/// valid multi-byte UTF-8 sequences as invalid ones. Legacy single-byte text almost
/// never forms a valid multi-byte sequence by chance.
fn mostly_utf8(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return true;
    }
    let (mut valid, mut invalid) = (0usize, 0usize);
    for chunk in bytes.utf8_chunks() {
        valid += chunk.valid().chars().filter(|c| !c.is_ascii()).count();
        invalid += usize::from(!chunk.invalid().is_empty());
    }
    valid >= invalid
}

/// Cyrillic words in Windows-1251 are runs of upper-half letters, while Western
/// accented letters in Windows-1252 sit next to ASCII letters. Only neighbouring
/// letters count, so ASCII-only markup such as `<font color="#ffff00">` around
/// every cue cannot outweigh short Cyrillic lines.
fn cyrillic(bytes: &[u8]) -> bool {
    let upper = |byte: u8| byte >= 0xC0;
    let (mut cyrillic, mut western) = (0usize, 0usize);
    for pair in bytes.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if upper(a) && upper(b) {
            cyrillic += 1;
        } else if (upper(a) && b.is_ascii_alphabetic()) || (a.is_ascii_alphabetic() && upper(b)) {
            western += 1;
        }
    }
    cyrillic > western
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| unit(*pair))
        .collect();
    let mut text = String::from('\u{feff}');
    text.push_str(&String::from_utf16_lossy(&units));
    if bytes.len() % 2 == 1 {
        text.push(char::REPLACEMENT_CHARACTER);
    }
    text
}

/// WHATWG mapping; unassigned bytes map to the C1 control of the same value.
const WINDOWS_1252: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

fn windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WINDOWS_1252[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// WHATWG mapping of 0x80..=0xBF; 0xC0..=0xFF are U+0410..=U+044F in order.
const WINDOWS_1251: [char; 64] = [
    '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}', '\u{040B}', '\u{040F}',
    '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{0098}', '\u{2122}', '\u{0459}', '\u{203A}', '\u{045A}', '\u{045C}', '\u{045B}', '\u{045F}',
    '\u{00A0}', '\u{040E}', '\u{045E}', '\u{0408}', '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}',
    '\u{0401}', '\u{00A9}', '\u{0404}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}',
    '\u{00B0}', '\u{00B1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
    '\u{0451}', '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
];

fn windows_1251(byte: u8) -> char {
    match byte {
        0x80..=0xBF => WINDOWS_1251[usize::from(byte - 0x80)],
        0xC0..=0xFF => char::from_u32(0x0410 + u32::from(byte - 0xC0)).expect("Cyrillic letter"),
        _ => char::from(byte),
    }
}
