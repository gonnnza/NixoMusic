//! Generadores de fixtures de audio sintético para tests sin binarios committeados.

use std::path::{Path, PathBuf};

/// Escribe un MP3 MPEG-1 Layer III (128 kbps, 44.1 kHz, mono) con ID3v2.3.
/// `seconds` controla la duración aproximada; lofty calcula la duración a
/// partir del tamaño y el bitrate cuando no hay cabecera Xing.
pub fn write_tagged_mp3(dir: &Path, name: &str, tags: &[(&str, &str)], seconds: u32) -> PathBuf {
    let path = dir.join(name);
    // 128 kbps => 16000 bytes/s; 417 bytes por frame MPEG1/L3/44.1k/128k/mono.
    let frame_count = (seconds as usize * 16_000) / 417 + 2;
    let mut bytes = id3v23(tags);
    for _ in 0..frame_count {
        bytes.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
        bytes.extend_from_slice(&[0u8; 413]);
    }
    std::fs::write(&path, bytes).expect("write mp3 fixture");
    path
}

/// Construye un bloque ID3v2.3 con frames de texto ISO-8859-1.
fn id3v23(tags: &[(&str, &str)]) -> Vec<u8> {
    let mut frames = Vec::new();
    for &(id, value) in tags {
        assert_eq!(id.len(), 4);
        let mut payload = Vec::with_capacity(value.len() + 1);
        payload.push(0x00);
        payload.extend_from_slice(value.as_bytes());
        frames.extend_from_slice(id.as_bytes());
        frames.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        frames.extend_from_slice(&[0, 0]);
        frames.extend_from_slice(&payload);
    }
    let mut out = Vec::with_capacity(10 + frames.len());
    out.extend_from_slice(b"ID3");
    out.extend_from_slice(&[3, 0, 0]);
    out.extend_from_slice(&synchsafe(frames.len() as u32));
    out.extend_from_slice(&frames);
    out
}

fn synchsafe(size: u32) -> [u8; 4] {
    [
        ((size >> 21) & 0x7f) as u8,
        ((size >> 14) & 0x7f) as u8,
        ((size >> 7) & 0x7f) as u8,
        (size & 0x7f) as u8,
    ]
}
