CREATE TABLE IF NOT EXISTS wishlist (
    igdb_id INTEGER PRIMARY KEY,
    game_json TEXT NOT NULL,
    added_at TEXT NOT NULL DEFAULT (datetime('now'))
);
