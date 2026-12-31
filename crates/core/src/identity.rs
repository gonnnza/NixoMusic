use std::path::Path;
use uuid::Uuid;

const NAMESPACE_PATH: Uuid = Uuid::from_bytes([
    0x6e, 0x69, 0x78, 0x6f, 0x00, 0x01, 0x50, 0x61, 0x74, 0x68, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
]);
const NAMESPACE_FINGERPRINT: Uuid = Uuid::from_bytes([
    0x6e, 0x69, 0x78, 0x6f, 0x00, 0x02, 0x46, 0x69, 0x6e, 0x67, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
]);
const NAMESPACE_ARTIST: Uuid = Uuid::from_bytes([
    0x6e, 0x69, 0x78, 0x6f, 0x00, 0x03, 0x41, 0x72, 0x74, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
]);
const NAMESPACE_ALBUM: Uuid = Uuid::from_bytes([
    0x6e, 0x69, 0x78, 0x6f, 0x00, 0x04, 0x41, 0x6c, 0x62, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
]);

/// UUIDv5 estable sobre la ruta canónica del archivo; base de `track.id`.
pub fn track_id(path: &Path) -> String {
    track_id_with_generation(path, 0)
}

pub fn track_id_with_generation(path: &Path, generation: u64) -> String {
    let mut key = path.as_os_str().as_encoded_bytes().to_vec();
    key.push(0);
    key.extend_from_slice(&generation.to_le_bytes());
    Uuid::new_v5(&NAMESPACE_PATH, &key).to_string()
}

/// Hash estable de identidad de contenido para `audit` (`possible_duplicate`).
pub fn fingerprint(title_norm: &str, artists_norm: &str, album_norm: &str) -> String {
    let key = format!("{title_norm}\0{artists_norm}\0{album_norm}");
    Uuid::new_v5(&NAMESPACE_FINGERPRINT, key.as_bytes()).to_string()
}

pub fn artist_id(name_norm: &str) -> String {
    Uuid::new_v5(&NAMESPACE_ARTIST, name_norm.as_bytes()).to_string()
}

pub fn album_id(title_norm: &str, album_artists_norm: &str) -> String {
    let key = format!("{title_norm}\0{album_artists_norm}");
    Uuid::new_v5(&NAMESPACE_ALBUM, key.as_bytes()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn track_id_is_stable_and_path_sensitive() {
        let a = track_id(&PathBuf::from("/music/A.flac"));
        assert_eq!(a, track_id(&PathBuf::from("/music/A.flac")));
        assert_ne!(a, track_id(&PathBuf::from("/music/B.flac")));
    }

    #[test]
    fn fingerprint_depends_on_normalized_identity() {
        let a = fingerprint("song", "artist", "album");
        assert_eq!(a, fingerprint("song", "artist", "album"));
        assert_ne!(a, fingerprint("song", "other", "album"));
    }
}
