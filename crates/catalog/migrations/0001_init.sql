CREATE TABLE IF NOT EXISTS track (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    title TEXT,
    title_norm TEXT NOT NULL,
    duration_secs INTEGER NOT NULL CHECK (duration_secs >= 0),
    year INTEGER CHECK (year IS NULL OR (year BETWEEN 1 AND 9999)),
    track_number INTEGER CHECK (track_number IS NULL OR track_number > 0),
    disc_number INTEGER CHECK (disc_number IS NULL OR disc_number > 0),
    size_bytes INTEGER NOT NULL CHECK (size_bytes > 0),
    date_modified INTEGER NOT NULL,
    is_local INTEGER NOT NULL DEFAULT 1 CHECK (is_local IN (0, 1)),
    date_added TEXT NOT NULL,
    artwork_path TEXT,
    missing_tags TEXT NOT NULL DEFAULT '[]',
    fingerprint TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS artist (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    name_norm TEXT NOT NULL UNIQUE,
    is_local INTEGER NOT NULL DEFAULT 1 CHECK (is_local IN (0, 1)),
    artwork_url TEXT
);

CREATE TABLE IF NOT EXISTS album (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    title_norm TEXT NOT NULL,
    year INTEGER CHECK (year IS NULL OR (year BETWEEN 1 AND 9999)),
    artwork_url TEXT,
    is_local INTEGER NOT NULL DEFAULT 1 CHECK (is_local IN (0, 1))
);

CREATE TABLE IF NOT EXISTS track_artist (
    track_id TEXT NOT NULL REFERENCES track(id) ON DELETE CASCADE,
    artist_id TEXT NOT NULL REFERENCES artist(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (track_id, artist_id, position)
);

CREATE TABLE IF NOT EXISTS track_album (
    track_id TEXT PRIMARY KEY REFERENCES track(id) ON DELETE CASCADE,
    album_id TEXT NOT NULL REFERENCES album(id) ON DELETE CASCADE,
    disc_number INTEGER,
    track_number INTEGER
);

CREATE TABLE IF NOT EXISTS album_artist (
    album_id TEXT NOT NULL REFERENCES album(id) ON DELETE CASCADE,
    artist_id TEXT NOT NULL REFERENCES artist(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (album_id, artist_id, position)
);

CREATE TABLE IF NOT EXISTS format (
    track_id TEXT PRIMARY KEY REFERENCES track(id) ON DELETE CASCADE,
    mime_type TEXT NOT NULL,
    codecs TEXT,
    bitrate INTEGER,
    sample_rate INTEGER,
    content_length INTEGER NOT NULL,
    loudness_db REAL
);

CREATE TABLE IF NOT EXISTS playlist (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS playlist_track (
    playlist_id TEXT NOT NULL REFERENCES playlist(id) ON DELETE CASCADE,
    track_id TEXT NOT NULL REFERENCES track(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, track_id, position)
);

CREATE TABLE IF NOT EXISTS local_music_alias (
    canonical_id TEXT NOT NULL,
    alias_kind TEXT NOT NULL,
    alias_value TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_track_title_norm ON track(title_norm);
CREATE INDEX IF NOT EXISTS idx_track_fingerprint ON track(fingerprint);
CREATE INDEX IF NOT EXISTS idx_track_date_modified ON track(date_modified);
CREATE INDEX IF NOT EXISTS idx_track_artist_artist ON track_artist(artist_id);
CREATE INDEX IF NOT EXISTS idx_track_album_album ON track_album(album_id);
CREATE INDEX IF NOT EXISTS idx_album_artist_artist ON album_artist(artist_id);
CREATE INDEX IF NOT EXISTS idx_alias_canonical ON local_music_alias(canonical_id);
