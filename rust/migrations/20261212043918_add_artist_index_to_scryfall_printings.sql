-- add_artist_index_to_scryfall_printings
--
-- Artist suggestions (`search_artists`) match a substring of `artist` and
-- group distinct artist names alphabetically. This covering index lets SQLite
-- scan distinct non-empty artist names in order without reading printing rows.

CREATE INDEX "scryfall_printings_artist_index"
ON "scryfall_printings" ("artist")
WHERE "artist" IS NOT NULL AND "artist" != '';
