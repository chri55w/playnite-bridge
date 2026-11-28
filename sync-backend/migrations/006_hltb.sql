CREATE TABLE IF NOT EXISTS game_hltb (
    game_id TEXT PRIMARY KEY REFERENCES games(id),
    main_story INTEGER NOT NULL DEFAULT 0,
    main_extra INTEGER NOT NULL DEFAULT 0,
    completionist INTEGER NOT NULL DEFAULT 0,
    url TEXT,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_game_hltb_main_story ON game_hltb(main_story);
