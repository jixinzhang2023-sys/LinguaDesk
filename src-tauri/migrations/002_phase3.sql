CREATE TABLE glossary_terms (
    id INTEGER PRIMARY KEY,
    source_term TEXT NOT NULL,
    translated_term TEXT NOT NULL,
    source_language TEXT NOT NULL DEFAULT 'auto',
    target_language TEXT NOT NULL,
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    UNIQUE (source_language, target_language, source_term)
);

CREATE TABLE subtitle_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    audio_source TEXT NOT NULL,
    source_language TEXT NOT NULL DEFAULT 'auto',
    target_language TEXT NOT NULL,
    model_id TEXT NOT NULL,
    region TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    duration_ms INTEGER
);

CREATE TABLE subtitle_segments (
    id INTEGER PRIMARY KEY,
    session_id INTEGER NOT NULL REFERENCES subtitle_sessions(id) ON DELETE CASCADE,
    provider_item_id TEXT NOT NULL,
    source_text TEXT NOT NULL,
    translated_text TEXT NOT NULL,
    speaker_id INTEGER,
    start_time_ms INTEGER,
    end_time_ms INTEGER,
    status TEXT NOT NULL DEFAULT 'final',
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (session_id, provider_item_id)
);
PRAGMA user_version = 2;
