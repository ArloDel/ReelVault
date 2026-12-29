-- A series is a row in movie too, so everything a film can do works for it as well.
ALTER TABLE movie ADD COLUMN kind TEXT NOT NULL DEFAULT 'movie' CHECK (kind IN ('movie', 'series'));

-- Season 0 holds the specials. A file of a series without a number is an extra.
ALTER TABLE media_file ADD COLUMN season INTEGER CHECK (season >= 0);
ALTER TABLE media_file ADD COLUMN episode INTEGER CHECK (episode >= 0);
ALTER TABLE media_file ADD COLUMN episode_end INTEGER CHECK (episode_end > episode);  -- two episodes in one file
-- Placed by the user. Scans and lookups leave it there.
ALTER TABLE media_file ADD COLUMN placement_locked INTEGER NOT NULL DEFAULT 0 CHECK (placement_locked IN (0, 1));

-- What TMDB says about episodes. Which ones the user has is in media_file.
CREATE TABLE episode (
    movie_id TEXT NOT NULL REFERENCES movie (id) ON DELETE CASCADE,
    season   INTEGER NOT NULL CHECK (season >= 0),
    number   INTEGER NOT NULL CHECK (number >= 0),
    title    TEXT,
    synopsis TEXT,
    PRIMARY KEY (movie_id, season, number)
) STRICT, WITHOUT ROWID;
