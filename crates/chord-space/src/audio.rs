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

/// The plain voice used in Chords mode: a sine with two quiet overtones.
const PLAIN_RATIOS: [f64; 3] = [1.0, 2.0, 3.0];
const PLAIN_AMPS: [f64; 3] = [1.0, 0.30, 0.10];

/// One chord to play.
pub struct Play {
    /// MIDI numbers; fractions are allowed.
    pub pitches: Vec<f64>,
    pub seconds: f32,
    /// Overtone ratios and amplitudes, or `None` for the plain voice.
    pub partials: Option<(Vec<f64>, Vec<f64>)>,
}

impl Play {
    pub fn plain(pitches: Vec<f64>, seconds: f32) -> Self {
        Self { pitches, seconds, partials: None }
    }
}

/// Chords waiting to be played.
#[derive(Resource, Default)]
pub struct PlayQueue(pub Vec<Play>);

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
    for play in queue.0.drain(..) {
        if play.pitches.is_empty() {
            continue;
        }
        let wav = match &play.partials {
            Some((ratios, amps)) => chord_wav(&play.pitches, play.seconds, ratios, amps),
            None => chord_wav(&play.pitches, play.seconds, &PLAIN_RATIOS, &PLAIN_AMPS),
        };
        let source = sources.add(AudioSource { bytes: wav.into() });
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

/// One soft voice per note: a sine for each overtone, a 10 ms attack and an
/// exponential release, mixed to stay well below full scale. Overtones
/// outside 20 Hz to 6 kHz are left out.
fn chord_wav(pitches: &[f64], seconds: f32, ratios: &[f64], amps: &[f64]) -> Vec<u8> {
    let seconds = seconds.clamp(0.1, 10.0);
    let count = (seconds * SAMPLE_RATE as f32) as usize;
    let weight: f32 = amps.iter().map(|a| a.abs() as f32).sum::<f32>().max(1.0);
    // 1.4 is the plain voice's total overtone weight, so it sounds as before.
    let gain = 0.35 * 1.4 / (weight * (pitches.len() as f32).sqrt());
    let attack = 0.010;
    let fade = 0.030;
    let mut samples = vec![0f32; count];
    for pitch in pitches {
        let fundamental = 440.0 * 2f32.powf((*pitch as f32 - 69.0) / 12.0);
        for (ratio, amp) in ratios.iter().zip(amps) {
            let frequency = fundamental * *ratio as f32;
            // Skip anything outside the audible, alias-free range.
            if !(20.0..6_000.0).contains(&frequency) {
                continue;
            }
            for (i, sample) in samples.iter_mut().enumerate() {
                let t = i as f32 / SAMPLE_RATE as f32;
                let envelope = (t / attack).min(1.0)
                    * (-3.0 * t / seconds).exp()
                    * ((seconds - t) / fade).clamp(0.0, 1.0);
                *sample += gain * *amp as f32 * (TAU * frequency * t).sin() * envelope;
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_has_a_header_and_the_right_length() {
        let wav = chord_wav(&[69.0], 0.5, &PLAIN_RATIOS, &PLAIN_AMPS);
        assert_eq!(wav.len(), 44 + 2 * 22_050);
        assert_eq!(&wav[..4], b"RIFF");
        assert!(wav[44..].iter().any(|b| *b != 0));
    }

    #[test]
    fn overtones_above_six_kilohertz_are_left_out() {
        // 440 Hz * 40 = 17.6 kHz: dropped, so only the amplitudes' total differs.
        let with = chord_wav(&[69.0], 0.2, &[1.0, 40.0], &[1.0, 0.0]);
        let without = chord_wav(&[69.0], 0.2, &[1.0], &[1.0]);
        assert_eq!(with, without);
        let loud = chord_wav(&[69.0], 0.2, &[1.0, 40.0], &[1.0, 1.0]);
        assert_ne!(loud, without); // quieter fundamental, but no 17.6 kHz tone
        let silent = chord_wav(&[69.0], 0.2, &[40.0], &[1.0]);
        assert!(silent[44..].iter().all(|b| *b == 0));
    }

    #[test]
    fn a_timbre_changes_the_sound() {
        let plain = chord_wav(&[60.0, 64.0], 0.2, &PLAIN_RATIOS, &PLAIN_AMPS);
        let odd = chord_wav(&[60.0, 64.0], 0.2, &[1.0, 3.0, 5.0], &[1.0, 0.5, 0.25]);
        assert_ne!(plain, odd);
    }
}
