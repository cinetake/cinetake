use super::*;

pub(super) struct Fixture {
    pub config: CacheConfig,
    sources: [PathBuf; 2],
    infos: [MediaInfo; 2],
    directory: tempfile::TempDir,
}

pub(super) struct Installed {
    pub source: PathBuf,
    pub info: MediaInfo,
    pub directory: PathBuf,
    pub video: PathBuf,
    pub key: Key,
    pub index_bytes: Vec<u8>,
}

impl Fixture {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let sources = [
            directory.path().join("opaque.mkv"),
            directory.path().join("alpha.mkv"),
        ];
        for (alpha, path) in sources.iter().enumerate() {
            let mut writer = MediaWriter::create_with_options(
                path,
                Some(&VideoSettings {
                    encoder: "ffv1".into(),
                    width: 32,
                    height: 24,
                    frame_rate: FrameRate::new(100, 1),
                    rate: RateControl::Quality(0),
                    keyframe_interval: Some(1),
                    preset: None,
                }),
                None,
                &[],
                None,
                &WriterOptions {
                    preserve_alpha: true,
                    ..Default::default()
                },
            )
            .unwrap();
            for frame in 0..3 {
                let mut rgba = Vec::new();
                for _y in 0..24 {
                    for x in 0..32 {
                        let pixel = if alpha == 1 {
                            [192, 128, 64, [0, 64, 128, 255][x / 8]]
                        } else {
                            [40 + frame * 40, 120, 200, 255]
                        };
                        rgba.extend_from_slice(&pixel);
                    }
                }
                writer.write_video(&rgba, 32, 24).unwrap();
            }
            writer.finish().unwrap();
        }
        let infos = sources
            .each_ref()
            .map(|path| ct_media::probe(path).unwrap());
        let config = CacheConfig {
            directory: directory.path().join("cache"),
            max_bytes: 2 * 1024 * 1024,
        };
        Self {
            config,
            sources,
            infos,
            directory,
        }
    }

    pub fn cache(&self) -> MediaCache {
        let cache = MediaCache::default();
        // No detached configuration-prune thread is needed for these fixtures.
        cache.config.lock().unwrap().value = Some(self.config.clone());
        cache
    }

    pub fn source(&self, alpha: bool) -> (&Path, &MediaInfo) {
        let slot = usize::from(alpha);
        (&self.sources[slot], &self.infos[slot])
    }

    pub fn install(&self, cache: &MediaCache, alpha: bool, magic: &[u8; 8]) -> Installed {
        self.install_profile(cache, alpha, 1, magic)
    }

    pub fn install_profile(
        &self,
        cache: &MediaCache,
        alpha: bool,
        profile: u32,
        magic: &[u8; 8],
    ) -> Installed {
        let slot = usize::from(alpha);
        let source = self.sources[slot].clone();
        let info = self.infos[slot].clone();
        let (_, config, key) = cache
            .prepare(&source, Asset::Proxy { stream: 0, profile }, None)
            .unwrap();
        let _guard = budget::acquire(&config).unwrap();
        fs::create_dir_all(namespace(&config)).unwrap();
        let directory = tempfile::Builder::new()
            .prefix("b-")
            .rand_bytes(24)
            .tempdir_in(namespace(&config))
            .unwrap();
        let path = directory.path();
        let id = path.file_name().unwrap().to_str().unwrap().to_owned();
        let lease = create_lease(&path.join(LEASE)).unwrap();
        write_new(
            &path.join(OWNER),
            &Owner {
                version: 1,
                id: id.clone(),
                key: key.clone(),
                info: info.clone(),
                reserved: config.max_bytes,
            },
        )
        .unwrap();
        let video = path.join(VIDEO);
        fs::copy(&source, &video).unwrap();
        // Independent literal encoding: neither current encode() nor generation
        // chooses the version/clock in this compatibility fixture.
        let mut bytes = magic.to_vec();
        for value in [0_u32, 32, 24, 32, 24] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&0_i64.to_le_bytes());
        bytes.extend_from_slice(&fs::metadata(&video).unwrap().len().to_le_bytes());
        bytes.extend_from_slice(&3_u32.to_le_bytes());
        for millis in [0, 10, 20] {
            bytes.extend_from_slice(&Time::from_millis(millis).0.to_le_bytes());
        }
        assert_eq!(bytes.len(), 48 + 3 * 8);
        write_bytes(&path.join(INDEX), &bytes).unwrap();
        write_new(
            &path.join(MANIFEST),
            &Manifest {
                version: 1,
                id,
                video_bytes: fs::metadata(&video).unwrap().len(),
                index_bytes: bytes.len() as u64,
            },
        )
        .unwrap();
        drop(lease);
        Installed {
            source,
            info,
            directory: directory.keep(),
            video,
            key,
            index_bytes: bytes,
        }
    }

    pub fn close(self) {
        self.directory.close().unwrap();
    }
}

pub(super) fn hit(cache: &MediaCache, installed: &Installed) -> Ready {
    cache
        .proxy_video(
            &installed.source,
            &installed.info,
            0,
            None,
            &|| false,
            |_| panic!("an already published compatible bundle must be reused"),
        )
        .unwrap()
}

pub(super) fn assert_alpha(decoder: &mut ct_media::proxy::ProxyDecoder, time: Time) {
    let picture = decoder.frame_at(time).unwrap().unwrap();
    assert_eq!(picture.pts, time);
    assert_eq!((picture.width, picture.height), (32, 24));
    for (x, expected) in [
        (4, [0, 0, 0, 0]),
        (12, [48, 32, 16, 64]),
        (20, [96, 64, 32, 128]),
        (28, [192, 128, 64, 255]),
    ] {
        assert_eq!(
            picture.pixel(x, 12),
            expected,
            "literal premultiplied stripe at x={x}"
        );
    }
}
