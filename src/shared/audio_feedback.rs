//! Small native playback path for shutter and Pomodoro audio feedback.

use lewton::inside_ogg::OggStreamReader;
use psimple::Simple;
use pulse::sample::{Format, Spec};
use pulse::stream::Direction;
use std::cell::RefCell;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const POMODORO_ALARM_WAV: &[u8] =
    include_bytes!("../../resources/assets/sound/polite-warning-tone.wav");

fn append_s16le_samples(pcm: &mut Vec<u8>, samples: &[i16]) {
    pcm.reserve(samples.len().saturating_mul(2));
    for sample in samples {
        pcm.extend_from_slice(&sample.to_le_bytes());
    }
}

fn decode_vorbis<R: Read + Seek>(input: R) -> io::Result<(Spec, Vec<u8>)> {
    let mut decoder = OggStreamReader::new(input).map_err(io::Error::other)?;
    let spec = Spec {
        format: Format::S16le,
        rate: decoder.ident_hdr.audio_sample_rate,
        channels: decoder.ident_hdr.audio_channels,
    };
    if !spec.is_valid() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported Vorbis sample format",
        ));
    }

    let mut pcm = Vec::new();
    while let Some(samples) = decoder.read_dec_packet_itl().map_err(io::Error::other)? {
        append_s16le_samples(&mut pcm, &samples);
    }
    if pcm.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Vorbis stream contains no audio samples",
        ));
    }
    Ok((spec, pcm))
}

pub fn play_shutter_sound() -> io::Result<()> {
    let sound_path = "/usr/share/sounds/freedesktop/stereo/camera-shutter.oga";
    let (spec, pcm) = decode_vorbis(BufReader::new(File::open(sound_path)?))?;
    let stream = Simple::new(
        None,
        "WiredOS",
        Direction::Playback,
        None,
        "Camera shutter",
        &spec,
        None,
        None,
    )
    .map_err(io::Error::other)?;
    stream.write(&pcm).map_err(io::Error::other)?;
    stream.drain().map_err(io::Error::other)
}

pub fn decode_wav_pcm16(bytes: &[u8]) -> io::Result<(Spec, Vec<u8>)> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a RIFF/WAVE stream",
        ));
    }
    let mut offset = 12usize;
    let mut spec: Option<Spec> = None;
    let mut data: Option<Vec<u8>> = None;

    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;
        let body_start = offset + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        let chunk = &bytes[body_start..body_end];

        if id == b"fmt " && chunk.len() >= 16 {
            let audio_format = u16::from_le_bytes([chunk[0], chunk[1]]);
            let channels = u16::from_le_bytes([chunk[2], chunk[3]]);
            let sample_rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            let bits_per_sample = u16::from_le_bytes([chunk[14], chunk[15]]);
            if audio_format != 1 || bits_per_sample != 16 || channels == 0 || channels > 8 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "unsupported WAV PCM format",
                ));
            }
            spec = Some(Spec {
                format: Format::S16le,
                rate: sample_rate,
                channels: channels as u8,
            });
        } else if id == b"data" {
            data = Some(chunk.to_vec());
        }

        // RIFF chunks are word-aligned (2-byte padding if odd size).
        offset = body_start.saturating_add(size + (size & 1));
    }

    let spec =
        spec.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing fmt chunk"))?;
    let pcm =
        data.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing data chunk"))?;
    if !spec.is_valid() || pcm.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid or empty WAV stream",
        ));
    }
    Ok((spec, pcm))
}

pub struct PomodoroSoundPlayer {
    stop_flag: RefCell<Option<Arc<AtomicBool>>>,
}

impl PomodoroSoundPlayer {
    pub fn new() -> Self {
        Self {
            stop_flag: RefCell::new(None),
        }
    }

    pub fn stop(&self) {
        if let Some(flag) = self.stop_flag.borrow_mut().take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    pub fn play(&self, loops: u32, on_natural_finish: impl FnOnce() + Send + 'static) {
        self.stop();
        let stop = Arc::new(AtomicBool::new(false));
        *self.stop_flag.borrow_mut() = Some(Arc::clone(&stop));

        std::thread::spawn(move || {
            let Ok((spec, pcm)) = decode_wav_pcm16(POMODORO_ALARM_WAV) else {
                if !stop.load(Ordering::Relaxed) {
                    on_natural_finish();
                }
                return;
            };
            let Ok(stream) = Simple::new(
                None,
                "WiredOS",
                Direction::Playback,
                None,
                "Pomodoro alarm",
                &spec,
                None,
                None,
            ) else {
                if !stop.load(Ordering::Relaxed) {
                    on_natural_finish();
                }
                return;
            };

            let iterations = loops.max(1);
            'outer: for _ in 0..iterations {
                for chunk in pcm.chunks(4096) {
                    if stop.load(Ordering::Relaxed) {
                        break 'outer;
                    }
                    if stream.write(chunk).is_err() {
                        break 'outer;
                    }
                }
            }
            if !stop.load(Ordering::Relaxed) {
                let _ = stream.drain();
                if !stop.load(Ordering::Relaxed) {
                    on_natural_finish();
                }
            }
        });
    }
}

#[cfg(test)]
#[path = "../../test/audio_feedback/tests.rs"]
mod tests;
