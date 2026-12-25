-- Every change to a film looks for another one with the same TMDB id.
CREATE INDEX movie_tmdb_id ON movie (tmdb_id);
