use super::Db;
use crate::error::{AppError, AppResult};
use crate::models::{
    CollectionRemoval, Game, GameFilterOptions, GameInstallation, GameLink, GamesQuery, HltbInfo,
    PaginatedGames, SourceCount,
};

/// Compute canonical key from source + gameId. Returns None if either is missing.
pub fn canonical_key(source: Option<&str>, game_id: Option<&str>) -> Option<String> {
    match (source, game_id) {
        (Some(s), Some(gid)) if !s.is_empty() && !gid.is_empty() => {
            Some(format!("{}:{}", s.to_lowercase(), gid))
        }
        _ => None,
    }
}

/// Upsert a game with conflict resolution. Returns Some(canonical_id) if synced, None if unsyncable.
pub fn upsert(db: &Db, game: &Game, client_id: &str) -> AppResult<Option<String>> {
    upsert_event(db, game, client_id, None)
}

pub fn upsert_event(
    db: &Db,
    game: &Game,
    client_id: &str,
    added_at: Option<&str>,
) -> AppResult<Option<String>> {
    let canon = canonical_key(game.source.as_deref(), game.game_id.as_deref());
    if canon.is_none() {
        return Ok(None); // unsyncable — no canonical key
    }

    let conn = db.lock().unwrap();
    let tx = conn.unchecked_transaction()?;
    let blocked: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM game_changes WHERE game_key=?1 AND active_id IS NULL AND (?2 IS NULL OR event_time >= ?2))",
        rusqlite::params![canon, added_at], |r| r.get(0))?;
    if blocked {
        return Ok(None);
    }

    // Check if a game with this canonical key already exists under a different ID
    let existing_id: Option<String> = if let Some(ref ck) = canon {
        tx.query_row(
            "SELECT id FROM games WHERE canonical_key = ?1 AND id != ?2",
            rusqlite::params![ck, game.id],
            |row| row.get(0),
        )
        .ok()
    } else {
        None
    };

    let target_id = existing_id.as_deref().unwrap_or(&game.id);

    // Upsert the game — LWW for scalar fields, MAX for monotonic fields
    tx.execute(
        "INSERT INTO games (id, name, sorting_name, description, notes, game_id, source,
            release_date, community_score, critic_score, user_score, favorite, hidden,
            completion_status, version, playtime, play_count, last_activity,
            canonical_key, client_modified, updated_at,
            cover_hash, icon_hash, background_hash)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20, datetime('now'),?21,?22,?23)
         ON CONFLICT(id) DO UPDATE SET
            name = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.name ELSE games.name END,
            sorting_name = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.sorting_name ELSE games.sorting_name END,
            description = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.description ELSE games.description END,
            notes = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.notes ELSE games.notes END,
            game_id = COALESCE(games.game_id, excluded.game_id),
            source = COALESCE(games.source, excluded.source),
            release_date = COALESCE(excluded.release_date, games.release_date),
            community_score = COALESCE(excluded.community_score, games.community_score),
            critic_score = COALESCE(excluded.critic_score, games.critic_score),
            user_score = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.user_score ELSE games.user_score END,
            favorite = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.favorite ELSE games.favorite END,
            hidden = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.hidden ELSE games.hidden END,
            completion_status = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.completion_status ELSE games.completion_status END,
            version = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.version ELSE games.version END,
            playtime = MAX(games.playtime, excluded.playtime),
            play_count = MAX(games.play_count, excluded.play_count),
            last_activity = CASE WHEN COALESCE(excluded.last_activity,'') > COALESCE(games.last_activity,'') THEN excluded.last_activity ELSE games.last_activity END,
            canonical_key = COALESCE(excluded.canonical_key, games.canonical_key),
            client_modified = CASE WHEN COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'') THEN excluded.client_modified ELSE games.client_modified END,
            cover_hash = COALESCE(excluded.cover_hash, games.cover_hash),
            icon_hash = COALESCE(excluded.icon_hash, games.icon_hash),
            background_hash = COALESCE(excluded.background_hash, games.background_hash),
            updated_at = CASE WHEN
                COALESCE(excluded.client_modified,'') > COALESCE(games.client_modified,'')
                OR excluded.playtime > games.playtime
                OR excluded.play_count > games.play_count
                OR COALESCE(excluded.last_activity,'') > COALESCE(games.last_activity,'')
                OR (games.canonical_key IS NULL AND excluded.canonical_key IS NOT NULL)
                OR (games.game_id IS NULL AND excluded.game_id IS NOT NULL)
                OR (games.source IS NULL AND excluded.source IS NOT NULL)
                OR (games.cover_hash IS NULL AND excluded.cover_hash IS NOT NULL)
                OR (games.icon_hash IS NULL AND excluded.icon_hash IS NOT NULL)
                OR (games.background_hash IS NULL AND excluded.background_hash IS NOT NULL)
                THEN datetime('now')
                ELSE games.updated_at
            END",
        rusqlite::params![
            target_id, game.name, game.sorting_name, game.description, game.notes,
            game.game_id, game.source, game.release_date,
            game.community_score, game.critic_score, game.user_score,
            game.favorite as i32, game.hidden as i32,
            game.completion_status, game.version,
            game.playtime, game.play_count, game.last_activity,
            canon, game.updated_at, // client_modified comes from game.updated_at (which is Game.Modified)
            game.cover_hash, game.icon_hash, game.background_hash,
        ],
    )?;

    // Register alias if the pushed ID differs from canonical target
    if existing_id.is_some() {
        tx.execute(
            "INSERT OR REPLACE INTO game_aliases (client_id, playnite_guid, canonical_id)
             VALUES (?1, ?2, ?3)",
            rusqlite::params![client_id, game.id, target_id],
        )?;
    }

    // Upsert collections (UNION merge — adds, never removes here)
    upsert_collections(&tx, target_id, "genre", &game.genres)?;
    upsert_collections(&tx, target_id, "category", &game.categories)?;
    upsert_collections(&tx, target_id, "tag", &game.tags)?;
    upsert_collections(&tx, target_id, "feature", &game.features)?;
    upsert_collections(&tx, target_id, "developer", &game.developers)?;
    upsert_collections(&tx, target_id, "publisher", &game.publishers)?;
    upsert_collections(&tx, target_id, "platform", &game.platforms)?;
    upsert_collections(&tx, target_id, "series", &game.series)?;

    // Upsert links (replace)
    tx.execute(
        "DELETE FROM game_links WHERE game_id = ?1",
        rusqlite::params![target_id],
    )?;
    for link in &game.links {
        tx.execute(
            "INSERT INTO game_links (game_id, name, url) VALUES (?1, ?2, ?3)",
            rusqlite::params![target_id, link.name, link.url],
        )?;
    }

    if let Some(hltb) = &game.hltb {
        tx.execute(
            "INSERT INTO game_hltb (game_id, main_story, main_extra, completionist, url, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
             ON CONFLICT(game_id) DO UPDATE SET main_story = excluded.main_story,
                main_extra = excluded.main_extra, completionist = excluded.completionist,
                url = excluded.url, updated_at = datetime('now')",
            rusqlite::params![target_id, hltb.main_story, hltb.main_extra, hltb.completionist, hltb.url],
        )?;
    }

    if let Some(time) = added_at {
        tx.execute("UPDATE game_changes SET event_time=?2, changed_by=?3 WHERE game_key=?1 AND (event_time IS NULL OR event_time < ?2)", rusqlite::params![canon,time,client_id])?;
    }
    tx.commit()?;
    Ok(Some(target_id.to_string()))
}

pub fn delete_event(
    db: &Db,
    source: &str,
    store_id: &str,
    time: &str,
    client: &str,
) -> AppResult<bool> {
    let key = canonical_key(Some(source), Some(store_id))
        .ok_or_else(|| AppError::BadRequest("Missing game identity".into()))?;
    let conn = db.lock().unwrap();
    let tx = conn.unchecked_transaction()?;
    let changed = tx.execute(
        "INSERT OR REPLACE INTO game_changes(game_key,source,store_id,event_time,changed_by)
        SELECT ?1,?2,?3,?4,?5 WHERE NOT EXISTS(SELECT 1 FROM game_changes WHERE game_key=?1 AND
        (event_time > ?4 OR (event_time=?4 AND active_id IS NULL)))",
        rusqlite::params![key, source, store_id, time, client],
    )?;
    if changed > 0 {
        for (table, column) in [
            ("client_games", "game_id"),
            ("game_aliases", "canonical_id"),
            ("collection_tombstones", "game_id"),
            ("game_collections", "game_id"),
            ("game_links", "game_id"),
            ("game_hltb", "game_id"),
            ("achievements", "game_id"),
            ("play_sessions", "game_id"),
        ] {
            tx.execute(&format!("DELETE FROM {table} WHERE {column} IN (SELECT id FROM games WHERE canonical_key=?1)"), [&key])?;
        }
        tx.execute("DELETE FROM games WHERE canonical_key=?1", [&key])?;
        tx.execute("UPDATE clients SET game_count=(SELECT COUNT(*) FROM client_games WHERE client_id=clients.id)", [])?;
    }
    let deleted = tx.query_row(
        "SELECT active_id IS NULL FROM game_changes WHERE game_key=?1",
        [&key],
        |r| r.get(0),
    )?;
    tx.commit()?;
    Ok(deleted)
}

pub fn change_page(db: &Db, since: &str, limit: i64) -> AppResult<crate::models::SyncPullResponse> {
    let revision = since
        .parse::<i64>()
        .map_err(|_| AppError::BadRequest("Invalid revision".into()))?;
    if revision < 0 || !(1..=5000).contains(&limit) {
        return Err(AppError::BadRequest("Invalid page".into()));
    }
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare("SELECT revision,source,store_id,active_id FROM game_changes WHERE revision>?1 ORDER BY revision LIMIT ?2")?;
    let mut rows = stmt.query(rusqlite::params![revision, limit + 1])?;
    let mut items = Vec::new();
    let mut cursor = revision;
    let mut has_more = false;
    while let Some(row) = rows.next()? {
        if items.len() == limit as usize {
            has_more = true;
            break;
        }
        cursor = row.get(0)?;
        let id: Option<String> = row.get(3)?;
        items.push(if let Some(id) = id {
            let game = find_on_connection(&conn,&id)?.ok_or_else(||AppError::Internal("Missing changed game".into()))?;
            serde_json::to_value(game).map_err(|e|AppError::Internal(e.to_string()))?
        } else {
            serde_json::json!({"deleted":true,"source":row.get::<_,String>(1)?,"gameId":row.get::<_,String>(2)?})
        });
    }
    Ok(crate::models::SyncPullResponse {
        items,
        cursor: cursor.to_string(),
        has_more,
    })
}

/// Process collection removals (tombstones)
pub fn apply_removals(db: &Db, removals: &[CollectionRemoval], client_id: &str) -> AppResult<()> {
    let conn = db.lock().unwrap();
    for removal in removals {
        let coll_type = match removal.field.as_str() {
            "categories" => "category",
            "tags" => "tag",
            "genres" => "genre",
            "features" => "feature",
            other => other,
        };
        for name in &removal.removed {
            // Insert tombstone
            conn.execute(
                "INSERT OR REPLACE INTO collection_tombstones (game_id, collection_type, collection_name, removed_by)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![removal.game_id, coll_type, name, client_id],
            )?;
            // Remove the association
            conn.execute(
                "DELETE FROM game_collections WHERE game_id = ?1 AND collection_id IN
                 (SELECT id FROM collection_items WHERE type = ?2 AND name = ?3)",
                rusqlite::params![removal.game_id, coll_type, name],
            )?;
        }
    }
    Ok(())
}

fn upsert_collections(
    conn: &rusqlite::Connection,
    game_id: &str,
    coll_type: &str,
    names: &[String],
) -> Result<(), rusqlite::Error> {
    for name in names {
        conn.execute(
            "INSERT OR IGNORE INTO collection_items (type, name) VALUES (?1, ?2)",
            rusqlite::params![coll_type, name],
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO game_collections (game_id, collection_id)
             SELECT ?1, id FROM collection_items WHERE type = ?2 AND name = ?3",
            rusqlite::params![game_id, coll_type, name],
        )?;
        // Remove tombstone if re-added
        conn.execute(
            "DELETE FROM collection_tombstones WHERE game_id = ?1 AND collection_type = ?2 AND collection_name = ?3",
            rusqlite::params![game_id, coll_type, name],
        )?;
    }
    Ok(())
}

pub fn find_by_id(db: &Db, id: &str) -> AppResult<Option<Game>> {
    let conn = db.lock().unwrap();
    find_on_connection(&conn, id)
}

fn find_on_connection(conn: &rusqlite::Connection, id: &str) -> AppResult<Option<Game>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, sorting_name, description, notes, game_id, source,
                release_date, community_score, critic_score, user_score,
                favorite, hidden, completion_status, version,
                playtime, play_count, last_activity, created_at, updated_at,
                cover_hash, icon_hash, background_hash
         FROM games WHERE id = ?1",
    )?;

    let result = stmt.query_row(rusqlite::params![id], game_from_row);

    match result {
        Ok(mut game) => {
            load_collections(&conn, &mut game)?;
            load_links(&conn, &mut game)?;
            load_hltb(&conn, &mut game)?;
            load_installations(&conn, &mut game)?;
            Ok(Some(game))
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(AppError::Database(e)),
    }
}

pub fn list(db: &Db, query: &GamesQuery) -> AppResult<PaginatedGames> {
    let conn = db.lock().unwrap();
    let limit = query.limit.unwrap_or(500).min(5000);
    let offset = query.offset.unwrap_or(0);

    let mut where_clauses = Vec::new();
    let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
    let mut param_idx = 1;

    if let Some(ref q) = query.q {
        where_clauses.push(format!("g.name LIKE ?{param_idx}"));
        params.push(Box::new(format!("%{q}%")));
        param_idx += 1;
    }
    if let Some(ref source) = query.source {
        where_clauses.push(format!("g.source = ?{param_idx}"));
        params.push(Box::new(source.clone()));
        param_idx += 1;
    }
    for (filter, coll_type) in [
        (&query.genre, "genre"),
        (&query.category, "category"),
        (&query.tag, "tag"),
    ] {
        if let Some(ref val) = filter {
            where_clauses.push(format!(
                "EXISTS (SELECT 1 FROM game_collections gc JOIN collection_items ci ON gc.collection_id = ci.id
                 WHERE gc.game_id = g.id AND ci.type = '{coll_type}' AND ci.name = ?{param_idx})"
            ));
            params.push(Box::new(val.clone()));
            param_idx += 1;
        }
    }
    if let Some(ref client_id) = query.installed_on {
        where_clauses.push(format!(
            "EXISTS (SELECT 1 FROM client_games cg WHERE cg.game_id = g.id AND cg.client_id = ?{param_idx} AND cg.is_installed = 1)"
        ));
        params.push(Box::new(client_id.clone()));
        param_idx += 1;
    }
    if query.include_hidden == Some(false) {
        where_clauses.push("g.hidden = 0".into());
    }
    if let Some(played) = query.played {
        where_clauses.push(if played {
            "g.playtime > 0".into()
        } else {
            "g.playtime = 0".into()
        });
    }
    match query.hltb.as_deref() {
        Some("known") => where_clauses.push("EXISTS (SELECT 1 FROM game_hltb h WHERE h.game_id = g.id AND h.main_story > 0)".into()),
        Some("short") => where_clauses.push("EXISTS (SELECT 1 FROM game_hltb h WHERE h.game_id = g.id AND h.main_story > 0 AND h.main_story < 18000)".into()),
        Some("medium") => where_clauses.push("EXISTS (SELECT 1 FROM game_hltb h WHERE h.game_id = g.id AND h.main_story >= 18000 AND h.main_story < 54000)".into()),
        Some("long") => where_clauses.push("EXISTS (SELECT 1 FROM game_hltb h WHERE h.game_id = g.id AND h.main_story >= 54000 AND h.main_story < 144000)".into()),
        Some("epic") => where_clauses.push("EXISTS (SELECT 1 FROM game_hltb h WHERE h.game_id = g.id AND h.main_story >= 144000)".into()),
        _ => {}
    }

    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_clauses.join(" AND "))
    };
    let sort_col = match query.sort.as_deref() {
        Some("playtime") => "g.playtime",
        Some("added") => "g.created_at",
        Some("release") => "g.release_date",
        Some("lastplayed") => "g.last_activity",
        _ => "g.name",
    };
    let sort_dir = if query.descending.unwrap_or(false) {
        "DESC"
    } else {
        "ASC"
    };

    let count_sql = format!("SELECT COUNT(*) FROM games g {where_sql}");
    let total: i64 = {
        let mut stmt = conn.prepare(&count_sql)?;
        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params.iter().map(|p| p.as_ref()).collect();
        stmt.query_row(param_refs.as_slice(), |row| row.get(0))?
    };

    let select_sql = format!(
        "SELECT g.id, g.name, g.sorting_name, g.description, g.notes, g.game_id, g.source,
                g.release_date, g.community_score, g.critic_score, g.user_score,
                g.favorite, g.hidden, g.completion_status, g.version,
                g.playtime, g.play_count, g.last_activity, g.created_at, g.updated_at,
                g.cover_hash, g.icon_hash, g.background_hash
         FROM games g {where_sql} ORDER BY {sort_col} {sort_dir} LIMIT ?{param_idx} OFFSET ?{}",
        param_idx + 1
    );
    params.push(Box::new(limit));
    params.push(Box::new(offset));

    let mut stmt = conn.prepare(&select_sql)?;
    let param_refs: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p.as_ref()).collect();
    let mut games = stmt
        .query_map(param_refs.as_slice(), game_from_row)?
        .collect::<Result<Vec<_>, _>>()?;

    for game in &mut games {
        load_collections(&conn, game)?;
        load_hltb(&conn, game)?;
    }

    Ok(PaginatedGames {
        total,
        offset,
        limit,
        games,
    })
}

pub fn count(db: &Db) -> AppResult<i64> {
    let conn = db.lock().unwrap();
    Ok(conn.query_row("SELECT COUNT(*) FROM games", [], |row| row.get(0))?)
}

pub fn total_playtime_hours(db: &Db) -> AppResult<f64> {
    let conn = db.lock().unwrap();
    let seconds: i64 =
        conn.query_row("SELECT COALESCE(SUM(playtime), 0) FROM games", [], |row| {
            row.get(0)
        })?;
    Ok(seconds as f64 / 3600.0)
}

pub fn sources_count(db: &Db) -> AppResult<Vec<SourceCount>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT COALESCE(source, 'Unknown') as s, COUNT(*) FROM games GROUP BY s ORDER BY COUNT(*) DESC LIMIT 20"
    )?;
    let results = stmt
        .query_map([], |row| {
            Ok(SourceCount {
                source: row.get(0)?,
                count: row.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(results)
}

pub fn filter_options(db: &Db) -> AppResult<GameFilterOptions> {
    let conn = db.lock().unwrap();
    let values = |sql: &str| -> Result<Vec<String>, rusqlite::Error> {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect()
    };

    Ok(GameFilterOptions {
        sources: values("SELECT DISTINCT source FROM games WHERE source IS NOT NULL AND source != '' ORDER BY source")?,
        genres: values("SELECT name FROM collection_items WHERE type = 'genre' ORDER BY name")?,
        tags: values("SELECT name FROM collection_items WHERE type = 'tag' ORDER BY name")?,
    })
}

/// Collect all distinct non-null image hashes currently referenced by games.
pub fn all_image_hashes(db: &Db) -> AppResult<std::collections::HashSet<String>> {
    let conn = db.lock().unwrap();
    let mut set = std::collections::HashSet::new();
    let mut stmt = conn.prepare(
        "SELECT cover_hash FROM games WHERE cover_hash IS NOT NULL
         UNION SELECT icon_hash FROM games WHERE icon_hash IS NOT NULL
         UNION SELECT background_hash FROM games WHERE background_hash IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    for row in rows {
        set.insert(row?);
    }
    Ok(set)
}

pub fn unsyncable_count(db: &Db) -> AppResult<i64> {
    let conn = db.lock().unwrap();
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM games WHERE canonical_key IS NULL",
        [],
        |row| row.get(0),
    )?)
}

// Pull cursors are opaque strings to the released Windows client. A timestamp
// alone cannot identify a page boundary when multiple rows share that timestamp.
pub fn changed_since(db: &Db, since: &str, limit: i64) -> AppResult<(Vec<Game>, bool, String)> {
    if !(1..=5000).contains(&limit) {
        return Err(AppError::BadRequest(
            "limit must be between 1 and 5000".into(),
        ));
    }
    let (timestamp, after_id): (String, Option<String>) =
        if let Some(encoded) = since.strip_prefix("games-v1:") {
            let (timestamp, id): (String, String) = serde_json::from_str(encoded)
                .map_err(|_| AppError::BadRequest("Invalid games pull cursor".into()))?;
            (timestamp, Some(id))
        } else {
            // Accept existing timestamp-only checkpoints, including the initial epoch.
            (since.to_string(), None)
        };
    let conn = db.lock().unwrap();
    let fetch_limit = limit + 1;
    let mut stmt = conn.prepare(
        "SELECT id, name, sorting_name, description, notes, game_id, source,
                release_date, community_score, critic_score, user_score,
                favorite, hidden, completion_status, version,
                playtime, play_count, last_activity, created_at, updated_at,
                cover_hash, icon_hash, background_hash
         FROM games
         WHERE updated_at > ?1 OR (updated_at = ?1 AND ?2 IS NOT NULL AND id > ?2)
         ORDER BY updated_at ASC, id ASC LIMIT ?3",
    )?;

    let games = stmt
        .query_map(
            rusqlite::params![timestamp, after_id, fetch_limit],
            game_from_row,
        )?
        .collect::<Result<Vec<_>, _>>()?;

    let has_more = games.len() as i64 > limit;
    let mut games: Vec<Game> = games.into_iter().take(limit as usize).collect();

    for game in &mut games {
        load_collections(&conn, game)?;
        load_links(&conn, game)?;
        load_hltb(&conn, game)?;
    }

    let cursor = match games.last() {
        Some(game) => {
            let timestamp = game
                .updated_at
                .as_ref()
                .ok_or_else(|| AppError::Internal("Game has no update timestamp".into()))?;
            format!(
                "games-v1:{}",
                serde_json::to_string(&(timestamp, &game.id))
                    .map_err(|e| AppError::Internal(e.to_string()))?
            )
        }
        None => since.to_string(),
    };
    Ok((games, has_more, cursor))
}

fn game_from_row(row: &rusqlite::Row) -> rusqlite::Result<Game> {
    let favorite_int: i32 = row.get(11)?;
    let hidden_int: i32 = row.get(12)?;
    Ok(Game {
        id: row.get(0)?,
        name: row.get(1)?,
        sorting_name: row.get(2)?,
        description: row.get(3)?,
        notes: row.get(4)?,
        game_id: row.get(5)?,
        source: row.get(6)?,
        release_date: row.get(7)?,
        community_score: row.get(8)?,
        critic_score: row.get(9)?,
        user_score: row.get(10)?,
        favorite: favorite_int != 0,
        hidden: hidden_int != 0,
        completion_status: row.get(13)?,
        version: row.get(14)?,
        playtime: row.get(15)?,
        play_count: row.get(16)?,
        last_activity: row.get(17)?,
        genres: Vec::new(),
        categories: Vec::new(),
        tags: Vec::new(),
        features: Vec::new(),
        developers: Vec::new(),
        publishers: Vec::new(),
        platforms: Vec::new(),
        series: Vec::new(),
        links: Vec::new(),
        cover_hash: row.get(20)?,
        icon_hash: row.get(21)?,
        background_hash: row.get(22)?,
        hltb: None,
        is_installed: None,
        installations: Vec::new(),
        created_at: row.get(18)?,
        updated_at: row.get(19)?,
    })
}

fn load_hltb(conn: &rusqlite::Connection, game: &mut Game) -> Result<(), rusqlite::Error> {
    game.hltb = conn
        .query_row(
            "SELECT main_story, main_extra, completionist, url FROM game_hltb WHERE game_id = ?1",
            rusqlite::params![game.id],
            |row| {
                Ok(HltbInfo {
                    main_story: row.get(0)?,
                    main_extra: row.get(1)?,
                    completionist: row.get(2)?,
                    url: row.get(3)?,
                })
            },
        )
        .ok();
    Ok(())
}

fn load_installations(conn: &rusqlite::Connection, game: &mut Game) -> Result<(), rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name, c.status, cg.game_id IS NOT NULL, COALESCE(cg.is_installed, 0),
                cg.install_size, cg.last_synced
         FROM clients c
         LEFT JOIN client_games cg ON cg.client_id = c.id AND cg.game_id = ?1
         WHERE c.status = 'active'
         ORDER BY c.name COLLATE NOCASE",
    )?;
    game.installations = stmt
        .query_map(rusqlite::params![game.id], |row| {
            Ok(GameInstallation {
                client_id: row.get(0)?,
                client_name: row.get(1)?,
                client_status: row.get(2)?,
                known: row.get::<_, i64>(3)? != 0,
                is_installed: row.get::<_, i64>(4)? != 0,
                install_size: row.get(5)?,
                last_synced: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(())
}

fn load_collections(conn: &rusqlite::Connection, game: &mut Game) -> Result<(), rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT ci.type, ci.name FROM game_collections gc
         JOIN collection_items ci ON gc.collection_id = ci.id
         WHERE gc.game_id = ?1 ORDER BY ci.type, ci.name",
    )?;
    for row in stmt.query_map(rusqlite::params![game.id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })? {
        let (coll_type, name) = row?;
        match coll_type.as_str() {
            "genre" => game.genres.push(name),
            "category" => game.categories.push(name),
            "tag" => game.tags.push(name),
            "feature" => game.features.push(name),
            "developer" => game.developers.push(name),
            "publisher" => game.publishers.push(name),
            "platform" => game.platforms.push(name),
            "series" => game.series.push(name),
            _ => {}
        }
    }
    Ok(())
}

fn load_links(conn: &rusqlite::Connection, game: &mut Game) -> Result<(), rusqlite::Error> {
    let mut stmt = conn.prepare("SELECT name, url FROM game_links WHERE game_id = ?1")?;
    game.links = stmt
        .query_map(rusqlite::params![game.id], |row| {
            Ok(GameLink {
                name: row.get(0)?,
                url: row.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn empty_query() -> GamesQuery {
        GamesQuery {
            q: None,
            source: None,
            genre: None,
            category: None,
            tag: None,
            installed_on: None,
            include_hidden: None,
            played: None,
            hltb: None,
            limit: None,
            offset: None,
            sort: None,
            descending: None,
        }
    }

    fn test_game(id: &str, status: &str, modified: &str) -> Game {
        Game {
            id: id.into(),
            name: "Test Game".into(),
            sorting_name: None,
            description: None,
            notes: None,
            game_id: Some("12345".into()),
            source: Some("Steam".into()),
            release_date: None,
            community_score: None,
            critic_score: None,
            user_score: None,
            favorite: false,
            hidden: false,
            completion_status: Some(status.into()),
            version: None,
            playtime: 0,
            play_count: 0,
            last_activity: None,
            genres: Vec::new(),
            categories: Vec::new(),
            tags: Vec::new(),
            features: Vec::new(),
            developers: Vec::new(),
            publishers: Vec::new(),
            platforms: Vec::new(),
            series: Vec::new(),
            links: Vec::new(),
            cover_hash: None,
            icon_hash: None,
            background_hash: None,
            hltb: None,
            is_installed: None,
            installations: Vec::new(),
            created_at: None,
            updated_at: Some(modified.into()),
        }
    }

    #[test]
    fn deleted_game_survives_retry_full_push_and_legacy_pull_until_explicit_readd() {
        let db = db::open_in_memory().unwrap();
        db::migrations::run(&db).unwrap();
        let game = test_game("original", "Playing", "2026-01-01T00:00:00Z");
        upsert(&db, &game, "first").unwrap();
        let initial = change_page(&db, "0", 1).unwrap();
        assert_eq!(initial.items[0]["name"], game.name);
        let deleted = "2026-01-02T00:00:00Z";
        delete_event(&db, "steam", "12345", deleted, "first").unwrap();
        let page = change_page(&db, &initial.cursor, 1).unwrap();
        assert_eq!(page.items[0]["deleted"], true);
        delete_event(&db, "steam", "12345", deleted, "first").unwrap();
        assert!(change_page(&db, &page.cursor, 1).unwrap().items.is_empty());
        let copy = test_game("other-guid", "Playing", "2026-01-04T00:00:00Z");
        assert!(upsert(&db, &copy, "second").unwrap().is_none());
        assert!(changed_since(&db, "1970", 1).unwrap().0.is_empty());
        assert!(
            upsert_event(&db, &copy, "second", Some("2026-01-01T00:00:00Z"))
                .unwrap()
                .is_none()
        );
        upsert_event(&db, &copy, "second", Some("2026-01-03T00:00:00Z")).unwrap();
        delete_event(&db, "steam", "12345", deleted, "first").unwrap();
        assert_eq!(
            change_page(&db, &page.cursor, 1).unwrap().items[0]["id"],
            "other-guid"
        );
        assert_eq!(count(&db).unwrap(), 1);
    }

    #[test]
    fn upsert_keeps_newer_completion_status_after_stale_push() {
        let db = db::open_in_memory().unwrap();
        db::migrations::run(&db).unwrap();

        upsert(
            &db,
            &test_game("game-1", "Playing", "2026-06-28T10:00:00Z"),
            "client-a",
        )
        .unwrap();
        upsert(
            &db,
            &test_game("game-1", "Abandoned", "2026-06-28T10:05:00Z"),
            "client-a",
        )
        .unwrap();

        let before_stale = find_by_id(&db, "game-1").unwrap().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));

        upsert(
            &db,
            &test_game("game-1", "Playing", "2026-06-28T10:00:00Z"),
            "client-a",
        )
        .unwrap();
        let after_stale = find_by_id(&db, "game-1").unwrap().unwrap();

        assert_eq!(after_stale.completion_status, Some("Abandoned".into()));
        assert_eq!(after_stale.updated_at, before_stale.updated_at);
    }

    #[test]
    fn list_filters_hidden_and_played_games_and_exposes_genre_and_tag_options() {
        let db = db::open_in_memory().unwrap();
        db::migrations::run(&db).unwrap();
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO games (id, name, hidden, playtime) VALUES ('unplayed', 'Unplayed', 0, 0)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO games (id, name, hidden, playtime, source) VALUES ('played', 'Played', 0, 60, 'Steam')", []).unwrap();
        conn.execute(
            "INSERT INTO games (id, name, hidden, playtime) VALUES ('hidden', 'Hidden', 1, 60)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO collection_items (type, name) VALUES ('genre', 'RPG'), ('tag', 'Co-op')",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO game_collections (game_id, collection_id) SELECT 'played', id FROM collection_items", []).unwrap();
        drop(conn);

        let mut visible = empty_query();
        visible.include_hidden = Some(false);
        assert_eq!(list(&db, &visible).unwrap().total, 2);

        let mut played = empty_query();
        played.include_hidden = Some(false);
        played.played = Some(true);
        assert_eq!(list(&db, &played).unwrap().games[0].id, "played");

        let mut unplayed = empty_query();
        unplayed.include_hidden = Some(false);
        unplayed.played = Some(false);
        assert_eq!(list(&db, &unplayed).unwrap().games[0].id, "unplayed");

        let options = filter_options(&db).unwrap();
        assert_eq!(options.sources, vec!["Steam"]);
        assert_eq!(options.genres, vec!["RPG"]);
        assert_eq!(options.tags, vec!["Co-op"]);
    }

    #[test]
    fn list_filters_by_how_long_to_beat_main_story() {
        let db = db::open_in_memory().unwrap();
        db::migrations::run(&db).unwrap();
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO games (id, name) VALUES ('short', 'Short'), ('epic', 'Epic')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO game_hltb (game_id, main_story) VALUES ('short', 14400), ('epic', 180000)",
            [],
        )
        .unwrap();
        drop(conn);

        let mut query = empty_query();
        query.hltb = Some("short".into());
        assert_eq!(list(&db, &query).unwrap().games[0].id, "short");
        query.hltb = Some("epic".into());
        assert_eq!(list(&db, &query).unwrap().games[0].id, "epic");
    }
}

#[cfg(test)]
mod pagination_tests {
    use super::*;
    use std::collections::HashSet;

    fn database() -> Db {
        let db = crate::db::open_in_memory().unwrap();
        crate::db::migrations::run(&db).unwrap();
        {
            let conn = db.lock().unwrap();
            // Reverse insertion order ensures ordering is explicit, not accidental.
            for i in (0..1001).rev() {
                conn.execute(
                    "INSERT INTO games (id, name, updated_at) VALUES (?1, 'Test', ?2)",
                    rusqlite::params![format!("game-{i:04}"), "2026-01-01 12:00:00"],
                )
                .unwrap();
            }
        }
        db
    }

    #[test]
    fn pages_through_equal_timestamps_without_loss_or_duplicates() {
        let db = database();
        for limit in [1, 7, 500, 1001, 5000] {
            let mut cursor = "1970-01-01T00:00:00Z".to_string();
            let mut ids = HashSet::new();
            loop {
                let (games, more, next) = changed_since(&db, &cursor, limit).unwrap();
                assert!(games.len() <= limit as usize);
                assert_ne!(cursor, next);
                for game in games {
                    assert!(ids.insert(game.id), "duplicate game across pages");
                }
                cursor = next;
                if !more {
                    break;
                }
                assert!(ids.len() < 1001, "pagination failed to terminate");
            }
            assert_eq!(ids.len(), 1001);
            let (empty, more, next) = changed_since(&db, &cursor, limit).unwrap();
            assert!(empty.is_empty());
            assert!(!more);
            assert_eq!(cursor, next);
        }
    }

    #[test]
    fn persisted_cursor_receives_a_later_update() {
        let db = database();
        let (_, _, cursor) = changed_since(&db, "1970-01-01T00:00:00Z", 5000).unwrap();
        db.lock()
            .unwrap()
            .execute(
                "UPDATE games SET updated_at = '2026-01-01 12:00:01' WHERE id = 'game-0000'",
                [],
            )
            .unwrap();
        let (games, more, _) = changed_since(&db, &cursor, 500).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "game-0000");
        assert!(!more);
    }

    #[test]
    fn legacy_timestamp_and_invalid_inputs() {
        let db = database();
        let (games, more, cursor) = changed_since(&db, "2026-01-01 12:00:00", 500).unwrap();
        assert!(games.is_empty());
        assert!(!more);
        assert_eq!(cursor, "2026-01-01 12:00:00");
        for limit in [0, -1, 5001, i64::MAX] {
            assert!(matches!(
                changed_since(&db, "1970-01-01T00:00:00Z", limit),
                Err(AppError::BadRequest(_))
            ));
        }
        assert!(matches!(
            changed_since(&db, "games-v1:invalid", 500),
            Err(AppError::BadRequest(_))
        ));
    }
}
