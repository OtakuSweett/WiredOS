use super::{POMODORO_ALARM_WAV, append_s16le_samples, decode_vorbis, decode_wav_pcm16};
use std::io::{BufReader, Cursor};

#[test]
fn rejects_non_ogg_input_without_panicking() {
    assert!(decode_vorbis(Cursor::new(b"not an ogg stream".to_vec())).is_err());
}

#[test]
fn decodes_the_installed_freedesktop_shutter_sample() {
    let path = "/usr/share/sounds/freedesktop/stereo/camera-shutter.oga";
    let Ok(file) = std::fs::File::open(path) else {
        return;
    };
    let (spec, pcm) = decode_vorbis(BufReader::new(file)).unwrap();
    assert_eq!(spec.format, pulse::sample::Format::S16le);
    assert!(spec.rate > 0);
    assert!(spec.channels > 0);
    assert!(!pcm.is_empty());
}

#[test]
fn serializes_interleaved_samples_in_little_endian_order() {
    let mut pcm = Vec::new();
    append_s16le_samples(&mut pcm, &[0x1234, -2]);
    assert_eq!(pcm, [0x34, 0x12, 0xfe, 0xff]);
}

#[test]
fn decodes_embedded_pomodoro_wav_alarm_1_to_1() {
    let (spec, pcm) = decode_wav_pcm16(POMODORO_ALARM_WAV).expect("valid embedded wav");
    assert_eq!(spec.format, pulse::sample::Format::S16le);
    assert_eq!(spec.rate, 44100);
    assert_eq!(spec.channels, 1);
    assert_eq!(pcm.len(), 176_400 * 2);
    assert!(decode_wav_pcm16(b"not-a-wav").is_err());
}
