//! Regenerated SRT/WebVTT documents must stay readable by this parser and by
//! strict third-party readers after timeline edits.

use super::*;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn spans(track: &CaptionTrack) -> Vec<(Time, Time)> {
    track.cues.iter().map(|cue| (cue.start, cue.end)).collect()
}

#[test]
fn submillisecond_edit_pieces_export_as_nonzero_cues_that_reimport() {
    let source = "1\n00:00:01,033 --> 00:00:02,000\nWords\n";
    // 30 fps frame 31 lies a third of a millisecond after the cue start.
    let frame = Time(729_120_000);
    let mut split = CaptionTrack::parse(source, CaptionFormat::Srt).unwrap();
    split.split_at(frame);
    let mut cut = CaptionTrack::parse(source, CaptionFormat::Srt).unwrap();
    cut.delete_range(frame, ms(1500), false);
    for (track, expected) in [
        (split, [(1033, 1034), (1033, 2000)]),
        (cut, [(1033, 1034), (1500, 2000)]),
    ] {
        track.validate().unwrap();
        assert!(track.cues[0].end - track.cues[0].start < ms(1));
        for format in [CaptionFormat::Srt, CaptionFormat::WebVtt] {
            let written = track.export(format);
            let read = CaptionTrack::parse(&written, format)
                .unwrap_or_else(|error| panic!("{format:?} reimport failed: {error}\n{written}"));
            assert_eq!(
                spans(&read),
                expected.map(|(start, end)| (ms(start), ms(end))),
                "{format:?}"
            );
        }
    }
}

#[test]
fn blank_text_lines_and_webvtt_arrows_keep_exported_cues_intact() {
    let mut track = CaptionTrack::default();
    track.add(ms(1000), ms(2000), "First paragraph\n\nSecond".into());
    track.add(ms(3000), ms(4000), "  \n".into());
    track.add(ms(5000), ms(6000), "a --> b\r\n \r\nc".into());
    let stored: Vec<_> = track.cues.iter().map(|cue| cue.text.clone()).collect();
    for (format, arrow) in [
        (CaptionFormat::Srt, "a --> b\nc"),
        (CaptionFormat::WebVtt, "a --&gt; b\nc"),
    ] {
        let written = track.export(format);
        let read = CaptionTrack::parse(&written, format)
            .unwrap_or_else(|error| panic!("{format:?} reimport failed: {error}\n{written}"));
        assert_eq!(spans(&read), spans(&track), "{format:?}");
        assert_eq!(
            read.cues
                .iter()
                .map(|cue| cue.text.as_str())
                .collect::<Vec<_>>(),
            ["First paragraph\nSecond", "", arrow],
            "{format:?}"
        );
    }
    assert_eq!(
        track
            .cues
            .iter()
            .map(|cue| cue.text.clone())
            .collect::<Vec<_>>(),
        stored,
        "export leaves the stored cue text unchanged"
    );
}

#[test]
fn edited_documents_number_srt_sequentially_and_keep_webvtt_ids_unique() {
    let srt = "1\n00:00:01,000 --> 00:00:02,000\nOne\n\n2\n00:00:03,000 --> 00:00:05,000\nTwo\n\n3\n00:00:06,000 --> 00:00:07,000\nThree\n";
    let vtt = "WEBVTT\n\nintro\n00:01.000 --> 00:02.000\nOne\n\nmiddle\n00:03.000 --> 00:05.000\nTwo\n\n00:06.000 --> 00:07.000\nThree\n";
    for (source, format) in [(srt, CaptionFormat::Srt), (vtt, CaptionFormat::WebVtt)] {
        let mut track = CaptionTrack::parse(source, format).unwrap();
        // The split tail copies the identifier; the added cue has none.
        track.split_at(ms(4000));
        track.add(ms(2200), ms(2800), "Inserted".into());
        assert_eq!(track.cues.len(), 5);
        let numbered =
            CaptionTrack::parse(&track.export(CaptionFormat::Srt), CaptionFormat::Srt).unwrap();
        assert_eq!(
            numbered
                .cues
                .iter()
                .map(|cue| cue.identifier.as_deref())
                .collect::<Vec<_>>(),
            ["1", "2", "3", "4", "5"].map(Some),
            "{format:?} source"
        );
        let web = CaptionTrack::parse(&track.export(CaptionFormat::WebVtt), CaptionFormat::WebVtt)
            .unwrap();
        let ids: Vec<_> = web
            .cues
            .iter()
            .filter_map(|cue| cue.identifier.as_deref())
            .collect();
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "{format:?} source: {ids:?}");
        assert_eq!(web.cues.len(), 5);
        if format == CaptionFormat::WebVtt {
            assert_eq!(ids, ["intro", "middle"]);
        }
    }
}

#[test]
fn utf16_and_legacy_windows_code_pages_decode_before_parsing() {
    let text = "1\r\n00:00:01,000 --> 00:00:02,000\r\n„Grüße“ – 5 € für Sie\r\n";
    let utf16 = |unit: fn(u16) -> [u8; 2], bom: [u8; 2]| -> Vec<u8> {
        bom.into_iter()
            .chain(text.encode_utf16().flat_map(unit))
            .collect()
    };
    let cp1252: Vec<u8> = text
        .chars()
        .map(|c| match c {
            '„' => 0x84,
            '“' => 0x93,
            '–' => 0x96,
            '€' => 0x80,
            'ü' => 0xFC,
            'ß' => 0xDF,
            c => u8::try_from(c).unwrap(),
        })
        .collect();
    let utf8_bom: Vec<u8> = "\u{feff}".bytes().chain(text.bytes()).collect();
    for bytes in [
        utf16(u16::to_le_bytes, [0xFF, 0xFE]),
        utf16(u16::to_be_bytes, [0xFE, 0xFF]),
        cp1252,
        utf8_bom,
        text.as_bytes().to_vec(),
    ] {
        let track = CaptionTrack::parse(&decode_text(&bytes), CaptionFormat::Srt).unwrap();
        assert_eq!(track.cues.len(), 1);
        assert_eq!(track.cues[0].text, "„Grüße“ – 5 € für Sie");
        assert_eq!(spans(&track), [(ms(1000), ms(2000))]);
    }
    let russian = "1\r\n00:00:01,000 --> 00:00:02,000\r\nПривет, Ёлка ё №1\r\n";
    let cp1251: Vec<u8> = russian
        .chars()
        .map(|c| match c {
            'Ё' => 0xA8,
            'ё' => 0xB8,
            '№' => 0xB9,
            'А'..='я' => u8::try_from(u32::from(c) - 0x0410 + 0xC0).unwrap(),
            c => u8::try_from(c).unwrap(),
        })
        .collect();
    let track = CaptionTrack::parse(&decode_text(&cp1251), CaptionFormat::Srt).unwrap();
    assert_eq!(track.cues[0].text, "Привет, Ёлка ё №1");
}

/// Windows-1251 bytes of ASCII and basic Russian letters.
fn cp1251(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            'А'..='я' => u8::try_from(u32::from(c) - 0x0410 + 0xC0).unwrap(),
            c => u8::try_from(c).unwrap(),
        })
        .collect()
}

fn texts(bytes: &[u8]) -> Vec<String> {
    CaptionTrack::parse(&decode_text(bytes), CaptionFormat::Srt)
        .unwrap()
        .cues
        .into_iter()
        .map(|cue| cue.text)
        .collect()
}

#[test]
fn stray_bytes_in_utf8_files_keep_every_correct_character() {
    // A Windows-1252 line appended to a UTF-8 file.
    let mut appended =
        "1\n00:00:01,000 --> 00:00:02,000\nGrüße\n\n2\n00:00:03,000 --> 00:00:04,000\nf"
            .as_bytes()
            .to_vec();
    appended.extend([0xFC]);
    appended.extend(b"r Sie\n");
    assert_eq!(texts(&appended), ["Grüße", "f\u{FFFD}r Sie"]);
    // A Russian UTF-8 file cut off inside its last character.
    let full = "1\n00:00:01,000 --> 00:00:02,000\nПривет, мир".as_bytes();
    let cut = &full[..full.len() - 1];
    assert_eq!(texts(cut), ["Привет, ми\u{FFFD}"]);
    // A declared UTF-8 file stays UTF-8 even with a single stray byte.
    let mut declared = "\u{feff}1\n00:00:01,000 --> 00:00:02,000\nCaf"
        .as_bytes()
        .to_vec();
    declared.extend([0xE9, b'\n']);
    assert_eq!(texts(&declared), ["Caf\u{FFFD}"]);
    // Without UTF-8 evidence a lone upper-half byte is still a legacy letter.
    assert_eq!(texts(&declared[3..]), ["Café"]);
}

#[test]
fn cyrillic_cues_wrapped_in_font_tags_still_decode_as_windows_1251() {
    // Fan subtitles often colour every cue; the tag letters must not outvote
    // short Cyrillic lines.
    let russian = "1\r\n00:00:01,000 --> 00:00:02,000\r\n<font color=\"#ffff00\">Да, конечно.</font>\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\n<font color=\"#ffff00\">Нет.</font>\r\n\r\n3\r\n00:00:05,000 --> 00:00:06,000\r\n<font color=\"#ffff00\">Я тоже.</font>\r\n";
    assert_eq!(
        texts(&cp1251(russian)),
        [
            "<font color=\"#ffff00\">Да, конечно.</font>",
            "<font color=\"#ffff00\">Нет.</font>",
            "<font color=\"#ffff00\">Я тоже.</font>",
        ]
    );
    // The same markup around Western text keeps Windows-1252.
    let western: Vec<u8> =
        "1\r\n00:00:01,000 --> 00:00:02,000\r\n<font color=\"#ffff00\">Grüße, schön</font>\r\n"
            .chars()
            .map(|c| match c {
                'ü' => 0xFC,
                'ß' => 0xDF,
                'ö' => 0xF6,
                c => u8::try_from(c).unwrap(),
            })
            .collect();
    assert_eq!(
        texts(&western),
        ["<font color=\"#ffff00\">Grüße, schön</font>"]
    );
}
