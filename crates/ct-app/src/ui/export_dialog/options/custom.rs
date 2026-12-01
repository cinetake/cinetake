use super::*;
const CONTAINERS: [(Container, &str); 10] = [
    (Container::Mp4, "export-container-mp4"),
    (Container::Matroska, "export-container-mkv"),
    (Container::Mov, "export-container-mov"),
    (Container::WebM, "export-container-webm"),
    (Container::Avi, "export-container-avi"),
    (Container::Gif, "export-container-gif"),
    (Container::Wav, "export-container-wav"),
    (Container::Mp3, "export-container-mp3"),
    (Container::Flac, "export-container-flac"),
    (Container::Ogg, "export-container-ogg"),
];
pub(super) fn rows(ui: &mut egui::Ui, o: &mut ExportOptions) {
    combo(
        ui,
        "export-container",
        &mut o.custom.container,
        &CONTAINERS.map(|(c, label)| (c, tr(label))),
    );
    if o.custom.container == Container::Gif {
        o.custom.video = None;
        o.custom.audio = None;
    } else {
        let mut videos = vec![(None, tr("export-codec-none"))];
        videos.extend(
            VideoCodec::ALL.map(|codec| (Some(codec), tr(&format!("export-video-{}", codec.id())))),
        );
        combo(ui, "export-video-codec", &mut o.custom.video, &videos);
        let mut audios = vec![(None, tr("export-codec-none"))];
        audios.extend(
            AudioCodec::ALL.map(|codec| (Some(codec), tr(&format!("export-audio-{}", codec.id())))),
        );
        combo(ui, "export-audio-codec", &mut o.custom.audio, &audios);
        if o.custom.audio.is_some_and(AudioCodec::has_bitrate) {
            number(
                ui,
                "export-audio-bitrate",
                &mut o.custom.audio_bitrate,
                8_000..=512_000,
            );
        }
    }
    if !o.custom.video.is_some_and(VideoCodec::has_rate_control) {
        // Fixed-profile and audio-only codecs have no adjustable video rate/pass.
        o.custom.rate = None;
        o.custom.passes = PassMode::Single;
    }
    if o.custom.video.is_some_and(VideoCodec::has_rate_control) {
        let mut mode = match o.custom.rate {
            None => 0,
            Some(RateControl::Quality(_)) => 1,
            Some(RateControl::Cbr { .. }) => 2,
            _ => 3,
        };
        let before = mode;
        combo(
            ui,
            "export-rate-mode",
            &mut mode,
            &[
                (0, tr("export-rate-auto")),
                (1, tr("export-rate-quality")),
                (2, tr("export-rate-cbr")),
                (3, tr("export-rate-vbr")),
            ],
        );
        if mode != before {
            o.custom.rate = match mode {
                0 => None,
                1 => Some(RateControl::Quality(20)),
                2 => Some(RateControl::Cbr {
                    bitrate: 8_000_000,
                    buffer: 16_000_000,
                }),
                _ => Some(RateControl::Vbr {
                    average: 8_000_000,
                    max: 12_000_000,
                    buffer: 24_000_000,
                }),
            };
        }
        match &mut o.custom.rate {
            Some(RateControl::Quality(value)) => {
                ui.label(tr("export-quality-value"));
                let response = ui.add(egui::DragValue::new(value).range(0..=63));
                accessible_name(&response, &tr("export-quality-value"));
                ui.end_row();
            }
            Some(RateControl::Cbr { bitrate, buffer }) => {
                number(ui, "export-bitrate", bitrate, 1_000..=1_000_000_000);
                number(ui, "export-buffer-size", buffer, 1_000..=i32::MAX as u64);
            }
            Some(RateControl::Vbr {
                average,
                max,
                buffer,
            }) => {
                number(ui, "export-bitrate", average, 1_000..=1_000_000_000);
                number(ui, "export-max-bitrate", max, 1_000..=1_000_000_000);
                number(ui, "export-buffer-size", buffer, 1_000..=i32::MAX as u64);
            }
            _ => {}
        }
        ui.label(tr("export-two-pass"));
        let mut two = o.custom.passes == PassMode::Two;
        if crate::ui::widgets::row_checkbox(ui, &mut two, &tr("export-two-pass")).changed() {
            o.custom.passes = if two { PassMode::Two } else { PassMode::Single };
        }
        ui.end_row();
    }
}
fn number(ui: &mut egui::Ui, key: &str, value: &mut u64, range: std::ops::RangeInclusive<u64>) {
    ui.label(tr(key));
    let response = ui.add(egui::DragValue::new(value).range(range).speed(1000));
    accessible_name(&response, &tr(key));
    ui.end_row();
}
