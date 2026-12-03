use crate::api::auth::client_id_from_token;
use crate::api::AppState;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::models::*;
use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sync/push", post(push))
        .route("/sync/pull", get(pull))
        .route("/sync/complete", post(complete))
        .route("/sync/status", get(status))
        .route("/sync/commands", get(get_commands))
        .route("/sync/commands/{id}/ack", post(ack_command))
        .route("/admin/resync", post(admin_resync))
}

async fn complete(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let client_id = client_id_from_token(&db, &auth).ok_or(AppError::Unauthorized)?;
        let now = chrono::Utc::now().to_rfc3339();
        db.lock().unwrap().execute(
            "UPDATE clients SET last_seen = ?2, last_sync = ?2 WHERE id = ?1",
            rusqlite::params![client_id, now],
        )?;
        Ok::<_, AppError>(())
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[cfg(test)]
mod completion_tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    fn test_router() -> (db::Db, Router) {
        let db = db::open_in_memory().unwrap();
        db::migrations::run(&db).unwrap();
        db.lock().unwrap().execute("INSERT INTO clients (id, name, api_key, status, created_at) VALUES ('client', 'Desktop', 'key', 'active', '2020-01-01')", []).unwrap();
        let state = AppState {
            db: db.clone(),
            admin_key: "admin".into(),
            registration_code: "code".into(),
            network: NetworkInfo {
                local_ip: None,
                tailscale_ip: None,
                tailscale_hostname: None,
                port: 19822,
                connect_url: String::new(),
                has_tailscale: false,
            },
            data_dir: Default::default(),
            wishlist_catalog: crate::api::wishlist::Catalog::new(None).unwrap(),
        };
        let router = crate::api::router(state, None);
        (db, router)
    }

    #[tokio::test]
    async fn completion_requires_client_auth_and_updates_timestamps_without_log_entries() {
        let (db, router) = test_router();
        let request = |token: &str| {
            Request::builder()
                .method("POST")
                .uri("/api/sync/complete")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            router
                .clone()
                .oneshot(request("bad"))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            router.oneshot(request("key")).await.unwrap().status(),
            StatusCode::OK
        );
        let client = db::clients::find_by_id(&db, "client").unwrap().unwrap();
        assert!(client.last_seen.is_some());
        assert_eq!(client.last_seen, client.last_sync);
        let logs: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM sync_log", [], |row| row.get(0))
            .unwrap();
        assert_eq!(logs, 0);
    }

    #[tokio::test]
    async fn offline_peer_pulls_deletion_after_pushing_its_stale_copy() {
        let (db, router) = test_router();
        db.lock().unwrap().execute("INSERT INTO clients(id,name,api_key,status) VALUES('peer','Peer','peer-key','active')",[]).unwrap();
        async fn call(
            router: &Router,
            key: &str,
            uri: &str,
            payload: Option<serde_json::Value>,
        ) -> serde_json::Value {
            let req = Request::builder()
                .method(if payload.is_some() { "POST" } else { "GET" })
                .uri(uri)
                .header("authorization", format!("Bearer {key}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    payload.map(|p| p.to_string()).unwrap_or_default(),
                ))
                .unwrap();
            let res = router.clone().oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            serde_json::from_slice(&axum::body::to_bytes(res.into_body(), 100000).await.unwrap())
                .unwrap()
        }
        let game =
            serde_json::json!({"id":"original","name":"Example","source":"Steam","gameId":"10"});
        let push = |entity, item| Some(serde_json::json!({"entityType":entity,"items":[item]}));
        let post = "/api/sync/push";
        let pull = "/api/sync/pull?entity_type=gameEvents&since=";
        call(&router, "key", post, push("games", game.clone())).await;
        let initial = call(&router, "peer-key", &format!("{pull}0"), None).await;
        let event = serde_json::json!({"operation":"delete","source":"Steam","gameId":"10","time":"2026-01-01T00:00:00Z"});
        let ack = call(&router, "key", post, push("gameEvents", event)).await;
        assert_eq!(ack["accepted"], 1);
        let stale = call(&router, "peer-key", post, push("games", game.clone())).await;
        assert_eq!(stale["skipped"], 1);
        let deleted = call(
            &router,
            "peer-key",
            &format!("{pull}{}", initial["cursor"].as_str().unwrap()),
            None,
        )
        .await;
        assert_eq!(deleted["items"][0]["deleted"], true);
        let add = serde_json::json!({"operation":"add","time":"2026-01-02T00:00:00Z","game":game});
        call(&router, "key", post, push("gameEvents", add)).await;
        let restored = call(
            &router,
            "peer-key",
            &format!("{pull}{}", deleted["cursor"].as_str().unwrap()),
            None,
        )
        .await;
        assert_eq!(restored["items"][0]["name"], "Example");
    }
}

pub fn public_routes() -> Router<AppState> {
    Router::new()
        .route("/network", get(network_info))
        .route("/config/regcode", get(get_regcode))
        .route("/config/autostart", get(get_autostart).post(set_autostart))
}

async fn get_regcode(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"code": state.registration_code}))
}

async fn get_autostart() -> Json<serde_json::Value> {
    let enabled = autostart_shortcut_exists();
    Json(serde_json::json!({"enabled": enabled}))
}

#[derive(serde::Deserialize)]
struct AutostartRequest {
    enabled: bool,
}

async fn set_autostart(Json(req): Json<AutostartRequest>) -> AppResult<Json<serde_json::Value>> {
    if req.enabled {
        create_autostart_shortcut()?;
    } else {
        remove_autostart_shortcut()?;
    }
    Ok(Json(
        serde_json::json!({"ok": true, "enabled": req.enabled}),
    ))
}

fn startup_shortcut_path() -> std::path::PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    std::path::PathBuf::from(appdata)
        .join("Microsoft/Windows/Start Menu/Programs/Startup/PlayniteSync.lnk")
}

fn autostart_shortcut_exists() -> bool {
    startup_shortcut_path().exists()
}

fn create_autostart_shortcut() -> AppResult<()> {
    let exe = std::env::current_exe().map_err(|e| AppError::Internal(e.to_string()))?;
    let working_dir = exe.parent().unwrap_or(std::path::Path::new("."));
    let shortcut_path = startup_shortcut_path();

    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.Description = 'Playnite Sync Backend'; \
         $s.Save()",
        shortcut_path.display(),
        exe.display(),
        working_dir.display()
    );

    let output = std::process::Command::new("powershell")
        .args(["-Command", &script])
        .output()
        .map_err(|e| AppError::Internal(e.to_string()))?;

    if !output.status.success() {
        return Err(AppError::Internal(
            "Failed to create startup shortcut".into(),
        ));
    }
    tracing::info!("Autostart enabled");
    Ok(())
}

fn remove_autostart_shortcut() -> AppResult<()> {
    let path = startup_shortcut_path();
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| AppError::Internal(e.to_string()))?;
    }
    tracing::info!("Autostart disabled");
    Ok(())
}

async fn push(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SyncPushRequest>,
) -> AppResult<Json<SyncPushResponse>> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let db = state.db.clone();
    let auth_owned = auth.to_string();

    let data_dir = state.data_dir.clone();
    let result = tokio::task::spawn_blocking(move || {
        let client_id =
            client_id_from_token(&db, &auth_owned).ok_or_else(|| AppError::Unauthorized)?;
        db::clients::update_last_seen(&db, &client_id, None)?;

        match req.entity_type.as_str() {
            "games" => push_games(&db, &client_id, &req, &data_dir),
            "gameEvents" => push_events(&db, &client_id, &req),
            other => Err(AppError::BadRequest(format!(
                "Unknown entity_type: {other}"
            ))),
        }
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;

    Ok(Json(result))
}

fn push_events(db: &db::Db, client: &str, req: &SyncPushRequest) -> AppResult<SyncPushResponse> {
    let mut conflicts = 0;
    for item in &req.items {
        let field = |key: &str| {
            item[key]
                .as_str()
                .ok_or_else(|| AppError::BadRequest(format!("Missing {key}")))
        };
        let time = chrono::DateTime::parse_from_rfc3339(field("time")?)
            .map_err(|_| AppError::BadRequest("Invalid event time".into()))?
            .with_timezone(&chrono::Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true);
        match field("operation")? {
            "delete" => {
                if !db::games::delete_event(db, field("source")?, field("gameId")?, &time, client)?
                {
                    conflicts += 1;
                }
            }
            "add" => {
                let game: Game = serde_json::from_value(item["game"].clone())
                    .map_err(|e| AppError::BadRequest(e.to_string()))?;
                if let Some(id) = db::games::upsert_event(db, &game, client, Some(&time))? {
                    upsert_client_game(db, client, &id, &game)?;
                } else {
                    conflicts += 1;
                }
            }
            _ => return Err(AppError::BadRequest("Unknown game operation".into())),
        }
    }
    Ok(SyncPushResponse {
        accepted: req.items.len(),
        skipped: 0,
        conflicts,
        new_cursor: String::new(),
        missing_images: Vec::new(),
    })
}

fn push_games(
    db: &db::Db,
    client_id: &str,
    req: &SyncPushRequest,
    data_dir: &std::path::Path,
) -> AppResult<SyncPushResponse> {
    let mut accepted = 0;
    let mut skipped = 0;
    let mut conflicts = 0;
    let mut image_hashes = std::collections::HashSet::new();

    for item in &req.items {
        match serde_json::from_value::<Game>(item.clone()) {
            Ok(game) => {
                // Collect image hashes from pushed games
                if let Some(ref h) = game.cover_hash {
                    image_hashes.insert(h.clone());
                }
                if let Some(ref h) = game.icon_hash {
                    image_hashes.insert(h.clone());
                }
                if let Some(ref h) = game.background_hash {
                    image_hashes.insert(h.clone());
                }

                match db::games::upsert(db, &game, client_id)? {
                    Some(canonical_id) => {
                        upsert_client_game(db, client_id, &canonical_id, &game)?;
                        accepted += 1;
                    }
                    None => {
                        if skipped < 3 {
                            tracing::warn!(
                                "Skipped game '{}': source={:?} game_id={:?}",
                                game.name,
                                game.source,
                                game.game_id
                            );
                        }
                        skipped += 1;
                    }
                }
            }
            Err(e) => {
                if conflicts < 3 {
                    let preview = item.to_string();
                    let preview = if preview.len() > 200 {
                        &preview[..200]
                    } else {
                        &preview
                    };
                    tracing::warn!("Failed to parse game: {e} | JSON: {preview}");
                }
                conflicts += 1;
            }
        }
    }

    // Process collection removals (tombstones)
    if !req.removals.is_empty() {
        db::games::apply_removals(db, &req.removals, client_id)?;
    }

    // Find which image hashes the backend doesn't have on disk
    let missing_images: Vec<String> = image_hashes
        .into_iter()
        .filter(|h| !db::images::exists(data_dir, h))
        .collect();

    let now = chrono::Utc::now().to_rfc3339();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO sync_cursors (client_id, entity_type, last_sync_at)
             VALUES (?1, 'games', ?2) ON CONFLICT(client_id, entity_type) DO UPDATE SET last_sync_at = ?2",
            rusqlite::params![client_id, now],
        )?;
        let game_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM client_games WHERE client_id = ?1",
            rusqlite::params![client_id],
            |row| row.get(0),
        )?;
        conn.execute(
            "UPDATE clients SET game_count = ?2 WHERE id = ?1",
            rusqlite::params![client_id, game_count],
        )?;
        conn.execute(
            "INSERT INTO sync_log (client_id, entity_type, direction, record_count, status, started_at, completed_at)
             VALUES (?1, 'games', 'push', ?2, 'success', ?3, ?3)",
            rusqlite::params![client_id, accepted, now],
        )?;
    }

    Ok(SyncPushResponse {
        accepted,
        skipped,
        conflicts,
        new_cursor: now,
        missing_images,
    })
}

fn upsert_client_game(
    db: &db::Db,
    client_id: &str,
    canonical_id: &str,
    game: &Game,
) -> AppResult<()> {
    let conn = db.lock().unwrap();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO client_games (client_id, game_id, is_installed, playtime, play_count, last_activity, last_synced, client_modified)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8 WHERE EXISTS(SELECT 1 FROM games WHERE id=?2)
         ON CONFLICT(client_id, game_id) DO UPDATE SET
            is_installed = excluded.is_installed, playtime = excluded.playtime,
            play_count = excluded.play_count, last_activity = excluded.last_activity,
            last_synced = excluded.last_synced, client_modified = excluded.client_modified",
        rusqlite::params![client_id, canonical_id, game.is_installed.unwrap_or(false) as i32,
            game.playtime, game.play_count, game.last_activity, now, game.updated_at],
    )?;
    Ok(())
}

async fn pull(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SyncPullQuery>,
) -> AppResult<Json<SyncPullResponse>> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let db = state.db.clone();
    let auth_owned = auth.to_string();

    let result = tokio::task::spawn_blocking(move || {
        let _client_id =
            client_id_from_token(&db, &auth_owned).ok_or_else(|| AppError::Unauthorized)?;
        let since = query.since.as_deref().unwrap_or("1970-01-01T00:00:00Z");
        let limit = query.limit.unwrap_or(500);

        match query.entity_type.as_deref().unwrap_or("games") {
            "gameEvents" => db::games::change_page(&db, since, limit),
            "games" => {
                let (games, has_more, cursor) = db::games::changed_since(&db, since, limit)?;
                let items = games
                    .into_iter()
                    .map(|g| serde_json::to_value(g).unwrap_or_default())
                    .collect();
                Ok(SyncPullResponse {
                    items,
                    cursor,
                    has_more,
                })
            }
            other => Err(AppError::BadRequest(format!(
                "Unknown entity_type: {other}"
            ))),
        }
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;

    Ok(Json(result))
}

async fn status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let db = state.db.clone();
    let auth_owned = auth.to_string();

    let result = tokio::task::spawn_blocking(move || {
        let client_id =
            client_id_from_token(&db, &auth_owned).ok_or_else(|| AppError::Unauthorized)?;
        let conn = db.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT entity_type, last_sync_at FROM sync_cursors WHERE client_id = ?1")?;
        let cursors: serde_json::Map<String, serde_json::Value> = stmt
            .query_map(rusqlite::params![client_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|(k, v)| (k, serde_json::Value::String(v)))
            .collect();

        Ok::<_, AppError>(serde_json::json!({ "client_id": client_id, "cursors": cursors }))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;

    Ok(Json(result))
}

// --- Commands ---

async fn get_commands(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<Vec<ClientCommand>>> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let db = state.db.clone();
    let auth_owned = auth.to_string();

    let cmds = tokio::task::spawn_blocking(move || {
        let client_id =
            client_id_from_token(&db, &auth_owned).ok_or_else(|| AppError::Unauthorized)?;
        let conn = db.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, command, payload, created_at FROM client_commands
             WHERE client_id = ?1 AND acknowledged_at IS NULL ORDER BY id",
        )?;
        let cmds = stmt
            .query_map(rusqlite::params![client_id], |row| {
                Ok(ClientCommand {
                    id: row.get(0)?,
                    command: row.get(1)?,
                    payload: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok::<_, AppError>(cmds)
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;

    Ok(Json(cmds))
}

async fn ack_command(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(cmd_id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let db = state.db.clone();
    let auth_owned = auth.to_string();

    tokio::task::spawn_blocking(move || {
        let client_id =
            client_id_from_token(&db, &auth_owned).ok_or_else(|| AppError::Unauthorized)?;
        let conn = db.lock().unwrap();
        let changed = conn.execute(
            "UPDATE client_commands SET acknowledged_at = datetime('now')
             WHERE id = ?1 AND client_id = ?2 AND acknowledged_at IS NULL",
            rusqlite::params![cmd_id, client_id],
        )?;
        if changed == 0 {
            return Err(AppError::NotFound("Command not found".into()));
        }
        Ok::<_, AppError>(())
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;

    Ok(Json(serde_json::json!({"ok": true})))
}

// --- Admin ---

#[derive(serde::Deserialize)]
struct ResyncRequest {
    client_id: Option<String>, // None = all clients
}

async fn admin_resync(
    State(state): State<AppState>,
    Json(req): Json<ResyncRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let db = state.db.clone();

    let count = tokio::task::spawn_blocking(move || {
        let conn = db.lock().unwrap();
        let clients: Vec<String> = if let Some(ref cid) = req.client_id {
            vec![cid.clone()]
        } else {
            let mut stmt = conn.prepare("SELECT id FROM clients")?;
            let result = stmt
                .query_map([], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            result
        };
        for cid in &clients {
            conn.execute(
                "INSERT INTO client_commands (client_id, command) VALUES (?1, 'full_resync')",
                rusqlite::params![cid],
            )?;
        }
        Ok::<_, AppError>(clients.len())
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))??;

    Ok(Json(
        serde_json::json!({"ok": true, "clients_notified": count}),
    ))
}

// --- Network / Tailscale ---

async fn network_info(State(state): State<AppState>) -> AppResult<Json<NetworkInfo>> {
    Ok(Json(state.network.clone()))
}
