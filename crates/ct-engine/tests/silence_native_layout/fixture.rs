//! Generated WAVE_FORMAT_EXTENSIBLE preserves an explicit native speaker mask.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Fixture {
    directory: PathBuf,
    pub path: PathBuf,
}

impl Fixture {
    pub fn new(mask: u32, amplitudes: &[f32]) -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        assert_eq!(mask.count_ones() as usize, amplitudes.len());
        assert!(amplitudes.iter().any(|sample| sample.abs() >= 0.25));
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "ct-silence-native-layout-{}-{stamp}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        let fixture = Self {
            path: directory.join("generated.wav"),
            directory,
        };
        let channels = amplitudes.len() as u16;
        let block = channels * 4;
        let data_bytes = 48_000 * u32::from(block);
        let mut writer = std::io::BufWriter::new(std::fs::File::create_new(&fixture.path).unwrap());
        writer.write_all(b"RIFF").unwrap();
        writer.write_all(&(60 + data_bytes).to_le_bytes()).unwrap();
        writer.write_all(b"WAVEfmt ").unwrap();
        writer.write_all(&40_u32.to_le_bytes()).unwrap();
        writer.write_all(&0xFFFE_u16.to_le_bytes()).unwrap();
        writer.write_all(&channels.to_le_bytes()).unwrap();
        writer.write_all(&48_000_u32.to_le_bytes()).unwrap();
        writer
            .write_all(&(48_000 * u32::from(block)).to_le_bytes())
            .unwrap();
        writer.write_all(&block.to_le_bytes()).unwrap();
        writer.write_all(&32_u16.to_le_bytes()).unwrap();
        writer.write_all(&22_u16.to_le_bytes()).unwrap();
        writer.write_all(&32_u16.to_le_bytes()).unwrap();
        writer.write_all(&mask.to_le_bytes()).unwrap();
        // KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, in on-disk little-endian GUID order.
        writer
            .write_all(&[
                3, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
            ])
            .unwrap();
        writer.write_all(b"data").unwrap();
        writer.write_all(&data_bytes.to_le_bytes()).unwrap();
        for frame in 0..48_000 {
            let sign = if frame % 64 < 32 { 1.0 } else { -1.0 };
            for amplitude in amplitudes {
                writer.write_all(&(amplitude * sign).to_le_bytes()).unwrap();
            }
        }
        writer.flush().unwrap();
        drop(writer);
        fixture
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}
