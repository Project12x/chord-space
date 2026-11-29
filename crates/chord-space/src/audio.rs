//! Chord playback: each chord is synthesised into a short WAV buffer and
//! handed to Bevy's audio. With no audio device Bevy logs a warning and the
//! sound is not heard; Bevy then never despawns the player, so old players
//! are capped here.

use bevy::prelude::*;
use std::f32::consts::TAU;

const SAMPLE_RATE: u32 = 44_100;
/// Most chord players alive at once; older ones are removed.
const MAX_PLAYERS: usize = 6;

/// A chord player, numbered in spawn order.
#[derive(Component)]
pub struct ChordVoice(u64);

/// Chords waiting to be played: (pitches as MIDI numbers, seconds).
#[derive(Resource, Default)]
pub struct PlayQueue(pub Vec<(Vec<f64>, f32)>);

pub fn play_queued(
    mut queue: ResMut<PlayQueue>,
    mut sources: ResMut<Assets<AudioSource>>,
    mut commands: Commands,
    live: Query<(Entity, &ChordVoice)>,
    mut next_id: Local<u64>,
) {
    if queue.0.is_empty() {
        return;
    }
    let mut alive: Vec<(u64, Entity)> = live.iter().map(|(e, v)| (v.0, e)).collect();
    alive.sort_unstable();
    for (pitches, seconds) in queue.0.drain(..) {
        if pitches.is_empty() {
            continue;
        }
        let source = sources.add(AudioSource { bytes: chord_wav(&pitches, seconds).into() });
        let entity = commands
            .spawn((AudioPlayer::new(source), PlaybackSettings::DESPAWN, ChordVoice(*next_id)))
            .id();
        alive.push((*next_id, entity));
        *next_id += 1;
    }
    let excess = alive.len().saturating_sub(MAX_PLAYERS);
    for (_, entity) in alive.drain(..excess) {
        commands.entity(entity).despawn();
    }
}

/// One soft voice per note: a sine with two quiet overtones, a 10 ms attack
/// and an exponential release, mixed to stay well below full scale.
fn chord_wav(pitches: &[f64], seconds: f32) -> Vec<u8> {
    let seconds = seconds.clamp(0.1, 10.0);
    let count = (seconds * SAMPLE_RATE as f32) as usize;
    let gain = 0.35 / (pitches.len() as f32).sqrt();
    let attack = 0.010;
    let fade = 0.030;
    let mut samples = vec![0f32; count];
    for pitch in pitches {
        let frequency = 440.0 * 2f32.powf((*pitch as f32 - 69.0) / 12.0);
        // Skip anything outside the audible, alias-free range.
        if !(20.0..6_000.0).contains(&frequency) {
            continue;
        }
        for (i, sample) in samples.iter_mut().enumerate() {
            let t = i as f32 / SAMPLE_RATE as f32;
            let phase = TAU * frequency * t;
            let tone = phase.sin() + 0.30 * (2.0 * phase).sin() + 0.10 * (3.0 * phase).sin();
            let envelope = (t / attack).min(1.0)
                * (-3.0 * t / seconds).exp()
                * ((seconds - t) / fade).clamp(0.0, 1.0);
            *sample += gain * tone * envelope;
        }
    }

    let data_bytes = (count * 2) as u32;
    let mut wav = Vec::with_capacity(44 + count * 2);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav
}
