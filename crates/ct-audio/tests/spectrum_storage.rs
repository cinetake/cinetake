//! Generated PCM only; no audio device or source file is opened.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::time::Instant;

use ct_audio::spectrum::{HOP_FRAMES, SAMPLE_RATE, SpectrumAnalyzer};

thread_local! {
    static ALLOCATIONS: Cell<Option<usize>> = const { Cell::new(None) };
}

struct CountingAllocator;

fn count_allocation() {
    let _ = ALLOCATIONS.try_with(|count| {
        if let Some(value) = count.get() {
            count.set(Some(value + 1));
        }
    });
}

// SAFETY: every operation forwards the caller's pointer/layout unchanged to
// System. The thread-local counter owns no allocation or allocator resources.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_allocation();
        // SAFETY: GlobalAlloc's caller supplies a valid allocation layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count_allocation();
        // SAFETY: GlobalAlloc's caller supplies a valid allocation layout.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: this pointer/layout was allocated by the forwarded System call.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count_allocation();
        // SAFETY: the caller supplies the existing allocation and new valid size.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

struct CountingScope;

impl CountingScope {
    fn new() -> Self {
        ALLOCATIONS.with(|count| {
            assert!(count.get().is_none());
            count.set(Some(0));
        });
        Self
    }
}

impl Drop for CountingScope {
    fn drop(&mut self) {
        ALLOCATIONS.with(|count| count.set(None));
    }
}

fn second() -> Vec<f32> {
    (0..SAMPLE_RATE)
        .flat_map(|index| {
            let time = f64::from(index) / f64::from(SAMPLE_RATE);
            [
                (0.6 * (std::f64::consts::TAU * 375.0 * time).sin()) as f32,
                (0.3 * (std::f64::consts::TAU * 1500.0 * time).sin()) as f32,
            ]
        })
        .collect()
}

#[test]
fn streaming_allocates_nothing_after_construction_including_first_output() {
    let samples = second();
    let mut analyzer = SpectrumAnalyzer::new();
    let mut emitted = 0;
    let scope = CountingScope::new();
    for _ in 0..3 {
        for chunk in samples.chunks(HOP_FRAMES * 2) {
            analyzer
                .push(chunk, |frame| {
                    black_box(frame.amplitudes[0][16]);
                    black_box(frame.amplitudes[1][64]);
                    emitted += 1;
                })
                .unwrap();
        }
    }
    let allocations = ALLOCATIONS.with(|count| count.get().unwrap());
    drop(scope);
    assert_eq!(allocations, 0);
    assert_eq!(emitted, 296);
    assert_eq!(analyzer.position(), 144_000);
}

#[test]
#[ignore = "opt-in generated 600-second spectrum throughput measurement"]
fn generated_spectrum_release_benchmark() {
    const SECONDS: usize = 600;
    let samples = second();
    let mut analyzer = SpectrumAnalyzer::new();
    let mut emitted = 0;
    let mut last = (0.0, 0.0);
    let start = Instant::now();
    for _ in 0..SECONDS {
        for chunk in samples.chunks(HOP_FRAMES * 2) {
            analyzer
                .push(black_box(chunk), |frame| {
                    last = (frame.amplitudes[0][16], frame.amplitudes[1][64]);
                    black_box(&frame.amplitudes);
                    emitted += 1;
                })
                .unwrap();
        }
    }
    let elapsed = start.elapsed();
    assert_eq!(emitted, SECONDS * 100 - 4);
    assert_eq!(analyzer.position(), SECONDS as u64 * u64::from(SAMPLE_RATE));
    assert!((last.0 - 0.6).abs() < 1e-7);
    assert!((last.1 - 0.3).abs() < 1e-7);
    eprintln!(
        "spectrum: duration={SECONDS}s, elapsed={elapsed:?}, speed={:.2}x, outputs={emitted}, retained_pcm_frames=2048, retained_output_frames=1; no mixer, decoding or process-memory claim",
        SECONDS as f64 / elapsed.as_secs_f64()
    );
}
