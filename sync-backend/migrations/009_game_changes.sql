CREATE TABLE game_changes (
    revision INTEGER PRIMARY KEY AUTOINCREMENT,
    game_key TEXT NOT NULL UNIQUE,
    source TEXT NOT NULL,
    store_id TEXT NOT NULL,
    active_id TEXT,
    event_time TEXT,
    changed_by TEXT
);
INSERT INTO game_changes(game_key,source,store_id,active_id)
    SELECT canonical_key,source,game_id,id FROM games WHERE canonical_key IS NOT NULL;
CREATE TRIGGER game_changes_insert AFTER INSERT ON games WHEN NEW.canonical_key IS NOT NULL
BEGIN
    INSERT INTO game_changes(game_key,source,store_id,active_id)
    VALUES(NEW.canonical_key,NEW.source,NEW.game_id,NEW.id)
    ON CONFLICT(game_key) DO UPDATE SET revision=excluded.revision,active_id=excluded.active_id;
END;
CREATE TRIGGER game_changes_update AFTER UPDATE ON games WHEN NEW.canonical_key IS NOT NULL
BEGIN
    INSERT INTO game_changes(game_key,source,store_id,active_id)
    VALUES(NEW.canonical_key,NEW.source,NEW.game_id,NEW.id)
    ON CONFLICT(game_key) DO UPDATE SET revision=excluded.revision,active_id=excluded.active_id;
END;
