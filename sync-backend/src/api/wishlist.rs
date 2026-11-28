use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use reqwest::{Client, Url};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

use super::AppState;
use crate::{
    config::WishlistConfig,
    error::{AppError, AppResult},
};

#[derive(Clone)]
pub struct Catalog {
    client: Client,
    config: Option<Arc<WishlistConfig>>,
    token: Arc<Mutex<Option<(String, Instant)>>>,
}

#[derive(Debug, PartialEq)]
enum GameLink {
    Igdb(String),
    Steam(u32),
}

fn parse_link(input: &str) -> AppResult<GameLink> {
    let invalid =
        || AppError::BadRequest("Paste an IGDB game URL or a Steam store app URL.".into());
    let url = Url::parse(input.trim()).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err(invalid());
    }
    let segments: Vec<_> = url.path().trim_end_matches('/').split('/').collect();
    match (url.host_str(), segments.as_slice()) {
        (Some("igdb.com" | "www.igdb.com"), ["", "games", slug]) if valid_slug(slug) => {
            Ok(GameLink::Igdb(slug.to_string()))
        }
        (Some("store.steampowered.com"), ["", "app", id, ..]) => id
            .parse::<u32>()
            .ok()
            .filter(|id| *id > 0 && id.to_string() == segments[2])
            .map(GameLink::Steam)
            .ok_or_else(invalid),
        _ => Err(invalid()),
    }
}

fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 200
        && slug.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

#[derive(Deserialize)]
struct Token {
    access_token: String,
    expires_in: u64,
}

#[derive(Deserialize)]
struct IgdbGame {
    id: u64,
    name: String,
    slug: String,
    summary: Option<String>,
    first_release_date: Option<i64>,
    cover: Option<Cover>,
    #[serde(default)]
    genres: Vec<Named>,
    #[serde(default)]
    platforms: Vec<Named>,
    #[serde(default)]
    external_games: Vec<ExternalGame>,
}

#[derive(Deserialize)]
struct Cover {
    image_id: String,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct ExternalGame {
    uid: Option<String>,
    external_game_source: Option<Named>,
}

#[derive(Deserialize)]
struct SteamMatch {
    game: Option<u64>,
}

#[derive(Deserialize)]
struct DealLookup {
    game: Option<DealGame>,
}

#[derive(Deserialize)]
struct DealGame {
    slug: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct WishlistGame {
    id: u64,
    name: String,
    description: Option<String>,
    release_date: Option<String>,
    cover_url: Option<String>,
    genres: Vec<String>,
    platforms: Vec<String>,
    igdb_url: String,
    steam_url: Option<String>,
    deal_url: Option<String>,
}

impl Catalog {
    pub fn new(config: Option<WishlistConfig>) -> Result<Self, reqwest::Error> {
        Ok(Self {
            client: Client::builder()
                .timeout(Duration::from_secs(8))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            config: config.map(Arc::new),
            token: Arc::default(),
        })
    }

    async fn token(&self, config: &WishlistConfig) -> AppResult<String> {
        let mut cached = self.token.lock().await;
        if let Some((token, expires)) = cached.as_ref() {
            if *expires > Instant::now() {
                return Ok(token.clone());
            }
        }
        let response: Token = self
            .client
            .post("https://id.twitch.tv/oauth2/token")
            .form(&[
                ("client_id", config.igdb_client_id.as_str()),
                ("client_secret", config.igdb_client_secret.as_str()),
                ("grant_type", "client_credentials"),
            ])
            .send()
            .await
            .map_err(|_| igdb_error())?
            .error_for_status()
            .map_err(|_| igdb_error())?
            .json()
            .await
            .map_err(|_| igdb_error())?;
        *cached = Some((
            response.access_token.clone(),
            Instant::now() + Duration::from_secs(response.expires_in.saturating_sub(60)),
        ));
        Ok(response.access_token)
    }

    async fn query<T: DeserializeOwned>(
        &self,
        config: &WishlistConfig,
        endpoint: &str,
        query: String,
    ) -> AppResult<T> {
        let token = self.token(config).await?;
        self.client
            .post(format!("https://api.igdb.com/v4/{endpoint}"))
            .header("Client-ID", &config.igdb_client_id)
            .bearer_auth(token)
            .header("Accept", "application/json")
            .body(query)
            .send()
            .await
            .map_err(|_| igdb_error())?
            .error_for_status()
            .map_err(|_| igdb_error())?
            .json()
            .await
            .map_err(|_| igdb_error())
    }

    async fn resolve(&self, link: GameLink) -> AppResult<WishlistGame> {
        let config = self.config.as_ref().ok_or_else(|| {
            AppError::BadRequest(
                "Add IGDB credentials to the server's [wishlist] configuration to import games."
                    .into(),
            )
        })?;
        let (condition, input_app_id) = match link {
            GameLink::Igdb(slug) => (format!("slug = \"{slug}\""), None),
            GameLink::Steam(app_id) => {
                let matches: Vec<SteamMatch> = self.query(config, "external_games", format!(
                    "fields game; where external_game_source.name = \"Steam\" & uid = \"{app_id}\"; limit 50;"
                )).await?;
                let mut ids: Vec<_> = matches.into_iter().filter_map(|item| item.game).collect();
                ids.sort_unstable();
                ids.dedup();
                match ids.as_slice() {
                    [id] => (format!("id = {id}"), Some(app_id)),
                    [] => {
                        return Err(AppError::NotFound(
                            "IGDB has no match for this Steam app.".into(),
                        ))
                    }
                    _ => return Err(AppError::BadRequest(
                        "Several IGDB games match this Steam app. Paste the exact IGDB game link."
                            .into(),
                    )),
                }
            }
        };
        let games: Vec<IgdbGame> = self.query(config, "games", format!(
            "fields name,slug,summary,first_release_date,cover.image_id,genres.name,platforms.name,external_games.uid,external_games.external_game_source.name; where {condition}; limit 1;"
        )).await?;
        let game = games
            .into_iter()
            .next()
            .ok_or_else(|| AppError::NotFound("IGDB could not find this game.".into()))?;
        let mut steam_ids: Vec<u32> = game
            .external_games
            .iter()
            .filter(|item| {
                item.external_game_source
                    .as_ref()
                    .is_some_and(|source| source.name.eq_ignore_ascii_case("Steam"))
            })
            .filter_map(|item| item.uid.as_ref()?.parse().ok())
            .collect();
        steam_ids.sort_unstable();
        steam_ids.dedup();
        let app_id = input_app_id.or(match steam_ids.as_slice() {
            [id] => Some(*id),
            _ => None,
        });
        let deal_url = match (app_id, config.itad_api_key.as_deref()) {
            (Some(id), Some(key)) => self.deal_url(id, key).await,
            _ => None,
        };
        Ok(WishlistGame {
            id: game.id,
            name: game.name,
            description: game.summary,
            release_date: game
                .first_release_date
                .and_then(|timestamp| chrono::DateTime::from_timestamp(timestamp, 0))
                .map(|date| date.format("%Y-%m-%d").to_string()),
            cover_url: game
                .cover
                .filter(|cover| valid_slug(&cover.image_id))
                .map(|cover| {
                    format!(
                        "https://images.igdb.com/igdb/image/upload/t_cover_big/{}.jpg",
                        cover.image_id
                    )
                }),
            genres: game.genres.into_iter().map(|genre| genre.name).collect(),
            platforms: game
                .platforms
                .into_iter()
                .map(|platform| platform.name)
                .collect(),
            igdb_url: format!("https://www.igdb.com/games/{}", game.slug),
            steam_url: app_id.map(|id| format!("https://store.steampowered.com/app/{id}/")),
            deal_url,
        })
    }

    async fn deal_url(&self, app_id: u32, key: &str) -> Option<String> {
        let lookup: DealLookup = self
            .client
            .get("https://api.isthereanydeal.com/games/lookup/v1")
            .header("ITAD-API-Key", key)
            .query(&[("appid", app_id)])
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .await
            .ok()?;
        let slug = lookup.game?.slug;
        valid_slug(&slug).then(|| format!("https://isthereanydeal.com/game/{slug}/info/"))
    }
}

fn igdb_error() -> AppError {
    AppError::Internal(
        "IGDB lookup failed. Check the server's IGDB credentials and try again.".into(),
    )
}

#[derive(Deserialize)]
struct Import {
    url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Save {
    url: String,
    expected_id: u64,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(save))
        .route("/preview", post(preview))
        .route("/{id}", delete(remove))
}

async fn list(State(state): State<AppState>) -> AppResult<Json<Vec<WishlistGame>>> {
    let conn = state.db.lock().unwrap();
    let mut stmt =
        conn.prepare("SELECT game_json FROM wishlist ORDER BY added_at DESC, igdb_id DESC")?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let games = rows
        .iter()
        .map(|row| serde_json::from_str(row))
        .collect::<Result<_, _>>()
        .map_err(|_| AppError::Internal("Could not read saved wishlist games.".into()))?;
    Ok(Json(games))
}

async fn preview(
    State(state): State<AppState>,
    Json(input): Json<Import>,
) -> AppResult<Json<WishlistGame>> {
    Ok(Json(
        state
            .wishlist_catalog
            .resolve(parse_link(&input.url)?)
            .await?,
    ))
}

async fn save(State(state): State<AppState>, Json(input): Json<Save>) -> AppResult<StatusCode> {
    let game = state
        .wishlist_catalog
        .resolve(parse_link(&input.url)?)
        .await?;
    if game.id != input.expected_id {
        return Err(AppError::BadRequest(
            "The match changed. Preview this link again.".into(),
        ));
    }
    persist(&state.db, &game)?;
    Ok(StatusCode::NO_CONTENT)
}

fn persist(db: &crate::db::Db, game: &WishlistGame) -> AppResult<()> {
    let json = serde_json::to_string(game)
        .map_err(|_| AppError::Internal("Could not save the game.".into()))?;
    db.lock().unwrap().execute(
        "INSERT INTO wishlist (igdb_id, game_json) VALUES (?1, ?2)
         ON CONFLICT(igdb_id) DO UPDATE SET game_json = excluded.game_json",
        rusqlite::params![game.id, json],
    )?;
    Ok(())
}

async fn remove(State(state): State<AppState>, Path(id): Path<u64>) -> AppResult<StatusCode> {
    state
        .db
        .lock()
        .unwrap()
        .execute("DELETE FROM wishlist WHERE igdb_id = ?1", [id])?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{to_bytes, Body},
        http::Request,
    };
    use tower::ServiceExt;

    #[test]
    fn imports_game_links_and_rejects_untrusted_urls() {
        assert_eq!(
            parse_link("https://www.igdb.com/games/portal-2/").unwrap(),
            GameLink::Igdb("portal-2".into())
        );
        assert_eq!(
            parse_link("https://store.steampowered.com/app/620/Portal_2/?l=english").unwrap(),
            GameLink::Steam(620)
        );
        for input in [
            "https://igdb.com.example.org/games/portal-2",
            "https://ignored@igdb.com/games/portal-2",
            "https://igdb.com/games/a%22b",
            "https://store.steampowered.com/bundle/620",
            "https://store.steampowered.com/app/0",
        ] {
            assert!(parse_link(input).is_err(), "{input}");
        }
    }

    #[tokio::test]
    async fn wishlist_lists_one_entry_per_igdb_id_and_removes_it() {
        let db = crate::db::open_in_memory().unwrap();
        crate::db::migrations::run(&db).unwrap();
        let mut game: WishlistGame = serde_json::from_value(serde_json::json!({
            "id": 72, "name": "Portal 2", "genres": ["Puzzle"], "platforms": ["PC"],
            "igdbUrl": "https://www.igdb.com/games/portal-2"
        }))
        .unwrap();
        persist(&db, &game).unwrap();
        game.steam_url = Some("https://store.steampowered.com/app/620/".into());
        persist(&db, &game).unwrap();

        let router = crate::api::router(
            AppState {
                db,
                admin_key: "test".into(),
                registration_code: "test".into(),
                network: crate::models::NetworkInfo {
                    local_ip: None,
                    tailscale_ip: None,
                    tailscale_hostname: None,
                    port: 19822,
                    connect_url: String::new(),
                    has_tailscale: false,
                },
                data_dir: Default::default(),
                wishlist_catalog: Catalog::new(None).unwrap(),
            },
            None,
        );
        let request = |method, uri| {
            Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap()
        };
        let response = router
            .clone()
            .oneshot(request("GET", "/api/wishlist"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        let games: Vec<WishlistGame> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].steam_url, game.steam_url);

        let response = router
            .clone()
            .oneshot(request("DELETE", "/api/wishlist/72"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .oneshot(request("GET", "/api/wishlist"))
            .await
            .unwrap();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        assert!(serde_json::from_slice::<Vec<WishlistGame>>(&bytes)
            .unwrap()
            .is_empty());
    }
}
