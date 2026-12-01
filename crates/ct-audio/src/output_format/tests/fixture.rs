use crate::{AudioOutput, AudioSink, Shared, render, render_native};
use cpal::{FromSample, SizedSample};
use std::{
    fmt::Debug,
    sync::{Arc, atomic::Ordering},
};
fn setup(channels: u16) -> (AudioSink, rtrb::Consumer<f32>, Arc<Shared>) {
    let shared = Arc::new(Shared::new(48_000, channels));
    shared.paused.store(false, Ordering::Release);
    let (producer, consumer) = rtrb::RingBuffer::new(64);
    let sink = AudioSink {
        producer,
        shared: shared.clone(),
        pushed: 0,
    };
    (sink, consumer, shared)
}

pub(super) fn render_contract<T>(negative_half: T, positive_half: T, silence: T)
where
    T: SizedSample + FromSample<f32> + Debug,
{
    let (mut sink, mut consumer, shared) = setup(2);
    assert_eq!(sink.push(&[-0.5, 0.5]), 1);
    let mut out = [positive_half; 4];
    render_native(&mut out, &mut consumer, &shared);
    assert_eq!(out, [negative_half, positive_half, silence, silence]);
    assert_eq!(shared.played.load(Ordering::Acquire), 1);
    assert_eq!(shared.consumed.load(Ordering::Acquire), 1);
    assert_eq!(sink.buffered_frames(), 0);

    assert_eq!(sink.push(&[0.5, -0.5]), 1);
    shared.paused.store(true, Ordering::Release);
    out.fill(positive_half);
    render_native(&mut out, &mut consumer, &shared);
    assert_eq!(out, [silence; 4]);
    assert_eq!(
        consumer.slots(),
        2,
        "pause preserves the queued stereo frame"
    );
    assert_eq!(shared.played.load(Ordering::Acquire), 1);
    assert_eq!(shared.consumed.load(Ordering::Acquire), 1);
    shared.paused.store(false, Ordering::Release);
    render_native(&mut out, &mut consumer, &shared);
    assert_eq!(out, [positive_half, negative_half, silence, silence]);
    assert_eq!(shared.played.load(Ordering::Acquire), 2);
    assert_eq!(shared.consumed.load(Ordering::Acquire), 2);

    assert_eq!(sink.push(&[-0.5, 0.5]), 1);
    sink.clear();
    shared.paused.store(true, Ordering::Release);
    render_native(&mut out, &mut consumer, &shared);
    assert_eq!(out, [silence; 4]);
    assert_eq!(consumer.slots(), 0);
    assert_eq!(shared.played.load(Ordering::Acquire), 2);
    assert_eq!(shared.consumed.load(Ordering::Acquire), 3);

    let (mut sink, mut consumer, shared) = setup(1);
    assert_eq!(sink.push(&[0.5, -0.5]), 1);
    let mut mono = [positive_half];
    render_native(&mut mono, &mut consumer, &shared);
    assert_eq!(
        mono,
        [silence],
        "mono averages the stereo pair before conversion"
    );
    assert_eq!(shared.played.load(Ordering::Acquire), 1);

    let (mut sink, mut consumer, shared) = setup(4);
    assert_eq!(sink.push(&[-0.5, 0.5]), 1);
    out.fill(positive_half);
    render_native(&mut out, &mut consumer, &shared);
    assert_eq!(out, [negative_half, positive_half, silence, silence]);
    assert_eq!(shared.played.load(Ordering::Acquire), 1);
}

pub(super) fn samples<T>(input: &[f32], volume: f32, native: bool) -> Vec<T>
where
    T: SizedSample + FromSample<f32>,
{
    assert!(input.len().is_multiple_of(2));
    let (mut sink, mut consumer, shared) = setup(2);
    let output = AudioOutput {
        _stream: None,
        shared: shared.clone(),
    };
    output.set_volume(volume);
    assert_eq!(sink.push(input), input.len() / 2);
    let mut out = vec![T::EQUILIBRIUM; input.len()];
    if native {
        render_native(&mut out, &mut consumer, &shared);
    } else {
        render(&mut out, &mut consumer, &shared);
    }
    assert_eq!(
        shared.played.load(Ordering::Acquire),
        (input.len() / 2) as u64
    );
    assert_eq!(
        shared.consumed.load(Ordering::Acquire),
        (input.len() / 2) as u64
    );
    out
}

pub(super) fn native_mono<T>(input: &[f32], volume: f32) -> Vec<T>
where
    T: SizedSample + FromSample<f32>,
{
    assert!(input.len().is_multiple_of(2));
    let (mut sink, mut consumer, shared) = setup(1);
    let output = AudioOutput {
        _stream: None,
        shared: shared.clone(),
    };
    output.set_volume(volume);
    let frames = input.len() / 2;
    assert_eq!(sink.push(input), frames);
    let mut out = vec![T::EQUILIBRIUM; frames];
    render_native(&mut out, &mut consumer, &shared);
    assert_eq!(shared.played.load(Ordering::Acquire), frames as u64);
    assert_eq!(shared.consumed.load(Ordering::Acquire), frames as u64);
    assert_eq!(consumer.slots(), 0);
    out
}
