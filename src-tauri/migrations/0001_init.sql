-- Ids are UUID v4 text. Times are RFC 3339 UTC text. Paths ignore case, as Windows does.

CREATE TABLE library_folder (
    id              TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    volume_id       TEXT NOT NULL,                 -- drive serial, so a new drive letter is fine
    rel_path        TEXT NOT NULL COLLATE NOCASE,  -- relative to the drive root
    last_known_path TEXT NOT NULL,                 -- shown while the drive is away
    last_scanned_at TEXT,
    is_enabled      INTEGER NOT NULL DEFAULT 1 CHECK (is_enabled IN (0, 1)),
    removed_at      TEXT,                          -- hidden, never deleted
    UNIQUE (volume_id, rel_path)
) STRICT;

CREATE TABLE excluded_folder (
    id                TEXT PRIMARY KEY NOT NULL,
    library_folder_id TEXT NOT NULL REFERENCES library_folder (id) ON DELETE CASCADE,
    rel_path          TEXT NOT NULL COLLATE NOCASE,
    UNIQUE (library_folder_id, rel_path)
) STRICT;

CREATE TABLE movie (
    id                 TEXT PRIMARY KEY NOT NULL,
    title              TEXT NOT NULL,
    original_title     TEXT,
    release_year       INTEGER,
    synopsis           TEXT,
    runtime            INTEGER,                      -- minutes
    rating             REAL CHECK (rating BETWEEN 0 AND 10),
    directors_json     TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(directors_json)),
    cast_json          TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(cast_json)),
    poster_path        TEXT,
    backdrop_path      TEXT,
    tmdb_id            TEXT,
    match_state        TEXT NOT NULL DEFAULT 'pending'
        CHECK (match_state IN ('pending', 'matched', 'needs_review', 'not_found', 'manual')),
    locked_fields_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(locked_fields_json)),
    favorited_at       TEXT,
    watchlisted_at     TEXT,
    hidden_at          TEXT,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL
) STRICT;
CREATE INDEX movie_title ON movie (title);
CREATE INDEX movie_release_year ON movie (release_year);
CREATE INDEX movie_created_at ON movie (created_at);

-- No cascade from movie or library_folder: losing files would lose watch progress.
CREATE TABLE media_file (
    id                TEXT PRIMARY KEY NOT NULL,
    movie_id          TEXT NOT NULL REFERENCES movie (id),
    library_folder_id TEXT NOT NULL REFERENCES library_folder (id),
    rel_path          TEXT NOT NULL COLLATE NOCASE,  -- relative to the library folder
    file_name         TEXT NOT NULL,
    file_size         INTEGER NOT NULL,
    modified_at       TEXT NOT NULL,
    fingerprint       TEXT,
    container         TEXT,
    duration          INTEGER,                       -- seconds
    width             INTEGER,
    height            INTEGER,
    video_codec       TEXT,
    audio_codec       TEXT,
    status            TEXT NOT NULL DEFAULT 'available'
        CHECK (status IN ('available', 'offline', 'missing')),
    probe_error       TEXT,
    UNIQUE (library_folder_id, rel_path)
) STRICT;
CREATE INDEX media_file_movie_id ON media_file (movie_id);
CREATE INDEX media_file_fingerprint ON media_file (fingerprint);

CREATE TABLE genre (
    id   TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE
) STRICT;

CREATE TABLE movie_genre (
    movie_id TEXT NOT NULL REFERENCES movie (id) ON DELETE CASCADE,
    genre_id TEXT NOT NULL REFERENCES genre (id) ON DELETE CASCADE,
    PRIMARY KEY (movie_id, genre_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX movie_genre_genre_id ON movie_genre (genre_id);

CREATE TABLE watch_progress (
    media_file_id   TEXT PRIMARY KEY NOT NULL REFERENCES media_file (id) ON DELETE CASCADE,
    position_sec    INTEGER NOT NULL CHECK (position_sec >= 0),
    duration_sec    INTEGER,
    completed       INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0, 1)),
    last_watched_at TEXT NOT NULL
) STRICT;
CREATE INDEX watch_progress_last_watched_at ON watch_progress (last_watched_at);

CREATE TABLE setting (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL CHECK (json_valid(value))
) STRICT, WITHOUT ROWID;

CREATE VIRTUAL TABLE movie_fts USING fts5 (
    movie_id UNINDEXED,
    title,
    original_title,
    release_year,
    genres,
    directors,
    cast_names,
    tokenize = 'unicode61 remove_diacritics 2'
);
