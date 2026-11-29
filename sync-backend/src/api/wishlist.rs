use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get, post, put},
    Json, Router,
};
use reqwest::{Client, Url};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::HashMap,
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
    igdb_last_request: Arc<Mutex<Option<Instant>>>,
    import_jobs: Arc<Mutex<HashMap<uuid::Uuid, SteamWishlistImportProgress>>>,
}

#[derive(Debug, PartialEq)]
enum GameLink {
    Igdb(String),
    Steam(u32),
}

enum SteamWishlistLink {
    Profiles(String),
    Vanity(String),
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

fn parse_steam_wishlist(input: &str) -> AppResult<SteamWishlistLink> {
    let url = Url::parse(input.trim())
        .map_err(|_| AppError::BadRequest("Paste a Steam wishlist link.".into()))?;
    if url.scheme() != "https" || url.host_str() != Some("store.steampowered.com") {
        return Err(AppError::BadRequest("Paste a Steam wishlist link.".into()));
    }
    let segments: Vec<_> = url.path().trim_end_matches('/').split('/').collect();
    match segments.as_slice() {
        ["", "wishlist", "profiles", id]
            if id.bytes().all(|byte| byte.is_ascii_digit()) && !id.is_empty() =>
        {
            Ok(SteamWishlistLink::Profiles(id.to_string()))
        }
        ["", "wishlist", "id", name] if valid_slug(name) => {
            Ok(SteamWishlistLink::Vanity(name.to_string()))
        }
        _ => Err(AppError::BadRequest("Paste a Steam wishlist link.".into())),
    }
}

fn steam_wishlist_app_ids(page: &str) -> Vec<u32> {
    const APP_URL: &str = "store.steampowered.com/app/";
    let mut ids = page
        .match_indices(APP_URL)
        .filter_map(|(offset, _)| {
            let digits: String = page[offset + APP_URL.len()..]
                .chars()
                .take_while(|character| character.is_ascii_digit())
                .collect();
            digits
                .parse::<u32>()
                .ok()
                .filter(|id| *id > 0 && id.to_string() == digits)
        })
        .collect::<Vec<_>>();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn steam_profile_id(page: &str) -> Option<String> {
    page.match_indices("765611")
        .filter_map(|(offset, _)| {
            let id: String = page[offset..]
                .chars()
                .take_while(|character| character.is_ascii_digit())
                .collect();
            (id.len() == 17).then_some(id)
        })
        .next()
}

#[derive(Deserialize)]
struct SteamWishlistResponse {
    response: SteamWishlistItems,
}

#[derive(Deserialize)]
struct SteamWishlistItems {
    items: Vec<SteamWishlistItem>,
}

#[derive(Deserialize)]
struct SteamWishlistItem {
    appid: u32,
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WishlistSearchResult {
    name: String,
    url: String,
    cover_url: Option<String>,
    release_year: Option<String>,
    genres: Vec<String>,
    platforms: Vec<String>,
}

#[derive(Deserialize)]
struct DealLookup {
    game: Option<DealGame>,
}

#[derive(Deserialize)]
struct DealGame {
    id: String,
    slug: String,
}

#[derive(Deserialize)]
struct DealOverviewResponse {
    prices: Vec<DealOverview>,
}

#[derive(Deserialize)]
struct DealOverview {
    id: String,
    current: Option<CurrentDeal>,
    lowest: Option<CurrentDeal>,
}

#[derive(Deserialize)]
struct DealPrices {
    id: String,
    deals: Vec<CurrentDeal>,
}

#[derive(Deserialize)]
struct CurrentDeal {
    shop: DealShop,
    price: DealAmount,
    regular: DealAmount,
    cut: u8,
    url: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct DealShop {
    id: i64,
    name: String,
}

#[derive(Deserialize, Serialize)]
struct DealAmount {
    amount: f64,
    currency: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct WishlistPrice {
    shop: String,
    shop_id: i64,
    amount: f64,
    currency: String,
    regular_amount: f64,
    cut: u8,
    url: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct DealShopOption {
    id: i64,
    title: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PricingSettings {
    enabled: bool,
    country: String,
    shops: Vec<DealShopOption>,
    allowed_shop_ids: Vec<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdatePricingSettings {
    allowed_shop_ids: Vec<i64>,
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
    #[serde(default)]
    itad_id: Option<String>,
    #[serde(default)]
    current_price: Option<WishlistPrice>,
    #[serde(default)]
    store_prices: Vec<WishlistPrice>,
    #[serde(default)]
    lowest_price: Option<WishlistPrice>,
    #[serde(default)]
    owned: bool,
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
            igdb_last_request: Arc::default(),
            import_jobs: Arc::default(),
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
        // IGDB permits four requests per second. Keep this shared across every
        // catalog operation so bulk imports cannot silently lose later games.
        let mut last_request = self.igdb_last_request.lock().await;
        if let Some(last_request_at) = *last_request {
            let delay = Duration::from_millis(300).saturating_sub(last_request_at.elapsed());
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
        }
        *last_request = Some(Instant::now());
        drop(last_request);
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
        let deal_game = match (app_id, config.itad_api_key.as_deref()) {
            (Some(id), Some(key)) => self.deal_game(id, key).await,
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
            deal_url: deal_game.as_ref().map(deal_url),
            itad_id: deal_game.map(|game| game.id),
            current_price: None,
            store_prices: Vec::new(),
            lowest_price: None,
            owned: false,
        })
    }

    async fn search(&self, term: &str) -> AppResult<Vec<WishlistSearchResult>> {
        let config = self.config.as_ref().ok_or_else(|| AppError::BadRequest("Add IGDB credentials to search games.".into()))?;
        let safe = term.replace(['\\', '"'], " ");
        let games: Vec<IgdbGame> = self.query(config, "games", format!(
            "search \"{safe}\"; fields name,slug,first_release_date,cover.image_id,genres.name,platforms.name,external_games.uid,external_games.external_game_source.name; limit 10;"
        )).await?;
        Ok(games.into_iter().map(|game| WishlistSearchResult {
            name: game.name,
            url: format!("https://www.igdb.com/games/{}", game.slug),
            cover_url: game.cover.filter(|cover| valid_slug(&cover.image_id)).map(|cover| format!("https://images.igdb.com/igdb/image/upload/t_cover_small/{}.jpg", cover.image_id)),
            release_year: game.first_release_date.and_then(|value| chrono::DateTime::from_timestamp(value, 0)).map(|date| date.format("%Y").to_string()),
            genres: game.genres.into_iter().map(|genre| genre.name).take(3).collect(),
            platforms: game.platforms.into_iter().map(|platform| platform.name).take(2).collect(),
        }).collect())
    }

    async fn deal_game(&self, app_id: u32, key: &str) -> Option<DealGame> {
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
        let game = lookup.game?;
        (valid_slug(&game.slug) && !game.id.is_empty()).then_some(game)
    }

    async fn active_shops(&self, country: &str) -> AppResult<Vec<DealShopOption>> {
        self.client
            .get("https://api.isthereanydeal.com/service/shops/v1")
            .query(&[("country", country)])
            .send()
            .await
            .map_err(|_| itad_error())?
            .error_for_status()
            .map_err(|_| itad_error())?
            .json()
            .await
            .map_err(|_| itad_error())
    }

    async fn enrich_prices(
        &self,
        games: &mut [WishlistGame],
        allowed_shop_ids: &[i64],
    ) -> AppResult<()> {
        for game in games.iter_mut() {
            game.current_price = None;
            game.store_prices.clear();
            game.lowest_price = None;
        }
        let Some(config) = self.config.as_ref() else {
            return Ok(());
        };
        let Some(key) = config.itad_api_key.as_deref() else {
            return Ok(());
        };

        for game in games.iter_mut().filter(|game| game.itad_id.is_none()) {
            let Some(app_id) = steam_app_id(game.steam_url.as_deref()) else {
                continue;
            };
            let Some(itad_game) = self.deal_game(app_id, key).await else {
                continue;
            };
            game.deal_url = Some(deal_url(&itad_game));
            game.itad_id = Some(itad_game.id);
        }

        let ids: Vec<_> = games
            .iter()
            .filter_map(|game| game.itad_id.clone())
            .collect();
        if ids.is_empty() {
            return Ok(());
        }
        let mut request = self
            .client
            .post("https://api.isthereanydeal.com/games/overview/v2")
            .header("ITAD-API-Key", key)
            .query(&[("country", config.itad_country.as_str())]);
        if !allowed_shop_ids.is_empty() {
            let shops = allowed_shop_ids
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",");
            request = request.query(&[("shops", shops)]);
        }
        let overview: DealOverviewResponse = request
            .json(&ids)
            .send()
            .await
            .map_err(|_| itad_error())?
            .error_for_status()
            .map_err(|_| itad_error())?
            .json()
            .await
            .map_err(|_| itad_error())?;
        let mut request = self
            .client
            .post("https://api.isthereanydeal.com/games/prices/v3")
            .header("ITAD-API-Key", key)
            .query(&[
                ("country", config.itad_country.as_str()),
                ("capacity", "20"),
            ]);
        if !allowed_shop_ids.is_empty() {
            let shops = allowed_shop_ids
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",");
            request = request.query(&[("shops", shops)]);
        }
        let price_lists: Vec<DealPrices> = request
            .json(&ids)
            .send()
            .await
            .map_err(|_| itad_error())?
            .error_for_status()
            .map_err(|_| itad_error())?
            .json()
            .await
            .map_err(|_| itad_error())?;
        for price in overview.prices {
            if let Some(game) = games
                .iter_mut()
                .find(|game| game.itad_id.as_deref() == Some(&price.id))
            {
                game.lowest_price = price.lowest.map(wishlist_price);
                game.current_price = price.current.map(wishlist_price);
            }
        }
        for prices in price_lists {
            if let Some(game) = games
                .iter_mut()
                .find(|game| game.itad_id.as_deref() == Some(&prices.id))
            {
                let mut offers: Vec<_> = prices.deals.into_iter().map(wishlist_price).collect();
                offers.sort_by(|left, right| {
                    left.amount.total_cmp(&right.amount).then_with(|| {
                        let left_priority = allowed_shop_ids
                            .iter()
                            .position(|id| *id == left.shop_id)
                            .unwrap_or(usize::MAX);
                        let right_priority = allowed_shop_ids
                            .iter()
                            .position(|id| *id == right.shop_id)
                            .unwrap_or(usize::MAX);
                        left_priority.cmp(&right_priority)
                    })
                });
                game.store_prices = offers.into_iter().take(3).collect();
                if game.current_price.is_none() {
                    game.current_price = game.store_prices.first().cloned();
                }
            }
        }
        Ok(())
    }
}

fn wishlist_price(deal: CurrentDeal) -> WishlistPrice {
    WishlistPrice {
        shop: deal.shop.name,
        shop_id: deal.shop.id,
        amount: deal.price.amount,
        currency: deal.price.currency,
        regular_amount: deal.regular.amount,
        cut: deal.cut,
        url: deal.url,
    }
}

fn deal_url(game: &DealGame) -> String {
    format!("https://isthereanydeal.com/game/{}/info/", game.slug)
}

fn steam_app_id(url: Option<&str>) -> Option<u32> {
    let url = Url::parse(url?).ok()?;
    if url.host_str()? != "store.steampowered.com" {
        return None;
    }
    let segments: Vec<_> = url.path().trim_end_matches('/').split('/').collect();
    match segments.as_slice() {
        ["", "app", id, ..] => id.parse().ok(),
        _ => None,
    }
}

fn igdb_error() -> AppError {
    AppError::Internal(
        "IGDB lookup failed. Check the server's IGDB credentials and try again.".into(),
    )
}

fn itad_error() -> AppError {
    AppError::Internal(
        "IsThereAnyDeal pricing lookup failed. Check the API key and try again.".into(),
    )
}

#[derive(Deserialize)]
struct Import {
    url: String,
}

#[derive(Deserialize)]
struct Search { q: String }

#[derive(Deserialize)]
struct SteamWishlistImport {
    url: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SteamWishlistImportProgress {
    total: usize,
    processed: usize,
    imported: usize,
    skipped: usize,
    complete: bool,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SteamWishlistImportStarted {
    job_id: uuid::Uuid,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Save {
    url: String,
    expected_id: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reorder {
    ids: Vec<u64>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(save))
        .route("/preview", post(preview))
        .route("/search", post(search))
        .route("/import-steam", post(import_steam_wishlist))
        .route("/import-steam/{job_id}", get(steam_import_status))
        .route("/order", put(reorder))
        .route(
            "/settings",
            get(pricing_settings).put(update_pricing_settings),
        )
        .route("/{id}", delete(remove))
}

async fn list(State(state): State<AppState>) -> AppResult<Json<Vec<WishlistGame>>> {
    let rows = {
        let conn = state.db.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT game_json FROM wishlist ORDER BY sort_order, igdb_id")?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    let mut games: Vec<WishlistGame> = rows
        .iter()
        .map(|row| serde_json::from_str(row))
        .collect::<Result<_, _>>()
        .map_err(|_| AppError::Internal("Could not read saved wishlist games.".into()))?;
    let owned_steam_ids: std::collections::HashSet<u32> = state
        .db
        .lock()
        .unwrap()
        .prepare("SELECT game_id FROM games WHERE canonical_key LIKE 'steam:%'")?
        .query_map([], |row| row.get::<_, String>(0))?
        .filter_map(Result::ok)
        .filter_map(|id| id.parse().ok())
        .collect();
    for game in &mut games {
        game.owned = steam_app_id(game.steam_url.as_deref())
            .is_some_and(|id| owned_steam_ids.contains(&id));
    }
    let allowed_shops = allowed_shop_ids(&state.db)?;
    state
        .wishlist_catalog
        .enrich_prices(&mut games, &allowed_shops)
        .await?;
    for game in &games {
        persist(&state.db, game)?;
    }
    Ok(Json(games))
}

async fn pricing_settings(State(state): State<AppState>) -> AppResult<Json<PricingSettings>> {
    let Some(config) = state.wishlist_catalog.config.as_ref() else {
        return Ok(Json(PricingSettings {
            enabled: false,
            country: "US".into(),
            shops: vec![],
            allowed_shop_ids: allowed_shop_ids(&state.db)?,
        }));
    };
    let country = config.itad_country.clone();
    let shops = state.wishlist_catalog.active_shops(&country).await?;
    Ok(Json(PricingSettings {
        enabled: config.itad_api_key.is_some(),
        country,
        shops,
        allowed_shop_ids: allowed_shop_ids(&state.db)?,
    }))
}

async fn update_pricing_settings(
    State(state): State<AppState>,
    Json(input): Json<UpdatePricingSettings>,
) -> AppResult<StatusCode> {
    let ids: Vec<_> = input
        .allowed_shop_ids
        .into_iter()
        .filter(|id| *id > 0)
        .collect();
    let json = serde_json::to_string(&ids)
        .map_err(|_| AppError::Internal("Could not save price settings.".into()))?;
    state.db.lock().unwrap().execute(
        "UPDATE wishlist_price_settings SET allowed_shop_ids = ?1 WHERE id = 1",
        [json],
    )?;
    Ok(StatusCode::NO_CONTENT)
}

fn allowed_shop_ids(db: &crate::db::Db) -> AppResult<Vec<i64>> {
    let json: String = db.lock().unwrap().query_row(
        "SELECT allowed_shop_ids FROM wishlist_price_settings WHERE id = 1",
        [],
        |row| row.get(0),
    )?;
    Ok(serde_json::from_str(&json).unwrap_or_default())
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

async fn search(State(state): State<AppState>, Json(input): Json<Search>) -> AppResult<Json<Vec<WishlistSearchResult>>> {
    let term = input.q.trim();
    if term.len() < 2 { return Ok(Json(vec![])); }
    Ok(Json(state.wishlist_catalog.search(term).await?))
}

async fn import_steam_wishlist(
    State(state): State<AppState>,
    Json(input): Json<SteamWishlistImport>,
) -> AppResult<Json<SteamWishlistImportStarted>> {
    let path = match parse_steam_wishlist(&input.url)? {
        SteamWishlistLink::Profiles(id) => format!("profiles/{id}"),
        SteamWishlistLink::Vanity(name) => format!("id/{name}"),
    };
    let job_id = uuid::Uuid::new_v4();
    state.wishlist_catalog.import_jobs.lock().await.insert(
        job_id,
        SteamWishlistImportProgress {
            total: 0,
            processed: 0,
            imported: 0,
            skipped: 0,
            complete: false,
            error: None,
        },
    );
    let catalog = state.wishlist_catalog.clone();
    let db = state.db.clone();
    tokio::spawn(async move {
        if let Err(error) = run_steam_wishlist_import(&catalog, &db, &path, job_id).await {
            if let Some(progress) = catalog.import_jobs.lock().await.get_mut(&job_id) {
                progress.complete = true;
                progress.error = Some(error.to_string());
            }
        }
    });
    Ok(Json(SteamWishlistImportStarted { job_id }))
}

async fn steam_import_status(
    State(state): State<AppState>,
    Path(job_id): Path<uuid::Uuid>,
) -> AppResult<Json<SteamWishlistImportProgress>> {
    state
        .wishlist_catalog
        .import_jobs
        .lock()
        .await
        .get(&job_id)
        .cloned()
        .map(Json)
        .ok_or_else(|| AppError::NotFound("Steam wishlist import was not found.".into()))
}

async fn run_steam_wishlist_import(
    catalog: &Catalog,
    db: &crate::db::Db,
    path: &str,
    job_id: uuid::Uuid,
) -> AppResult<()> {
    let page = catalog
        .client
        .get(format!("https://store.steampowered.com/wishlist/{path}/"))
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .send()
        .await
        .map_err(|_| AppError::BadRequest("Steam wishlist could not be loaded. Check that its link is valid and accessible.".into()))?
        .error_for_status()
        .map_err(|_| AppError::BadRequest("Steam wishlist could not be loaded. Check that its link is valid and accessible.".into()))?
        .text()
        .await
        .map_err(|_| AppError::BadRequest("Steam wishlist could not be read. Please try again.".into()))?;
    let steam_id = steam_profile_id(&page).ok_or_else(|| {
        AppError::BadRequest("Steam did not expose this wishlist's profile ID.".into())
    })?;
    let response: SteamWishlistResponse = catalog
        .client
        .get("https://api.steampowered.com/IWishlistService/GetWishlist/v1/")
        .query(&[("steamid", steam_id)])
        .send()
        .await
        .map_err(|_| {
            AppError::BadRequest("Steam wishlist could not be loaded. Please try again.".into())
        })?
        .error_for_status()
        .map_err(|_| {
            AppError::BadRequest(
                "Steam wishlist could not be loaded. Check that it is accessible.".into(),
            )
        })?
        .json()
        .await
        .map_err(|_| AppError::BadRequest("Steam returned an invalid wishlist response.".into()))?;
    let mut app_ids: Vec<_> = response
        .response
        .items
        .into_iter()
        .map(|item| item.appid)
        .collect();
    app_ids.sort_unstable();
    app_ids.dedup();
    if app_ids.is_empty() {
        return Err(AppError::BadRequest(
            "Steam did not expose any games from this wishlist. Check the link and try again."
                .into(),
        ));
    }
    if app_ids.len() > 250 {
        return Err(AppError::BadRequest(
            "Steam wishlist imports are limited to 250 games at a time.".into(),
        ));
    }
    if let Some(progress) = catalog.import_jobs.lock().await.get_mut(&job_id) {
        progress.total = app_ids.len();
    }
    let mut imported = 0;
    let mut skipped = 0;
    for app_id in app_ids {
        match catalog.resolve(GameLink::Steam(app_id)).await {
            Ok(game) => {
                persist(db, &game)?;
                imported += 1;
            }
            Err(_) => skipped += 1,
        }
        if let Some(progress) = catalog.import_jobs.lock().await.get_mut(&job_id) {
            progress.processed += 1;
            progress.imported = imported;
            progress.skipped = skipped;
        }
    }
    if let Some(progress) = catalog.import_jobs.lock().await.get_mut(&job_id) {
        progress.complete = true;
    }
    Ok(())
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

async fn reorder(
    State(state): State<AppState>,
    Json(input): Json<Reorder>,
) -> AppResult<StatusCode> {
    let mut ids = input.ids.clone();
    ids.sort_unstable();
    ids.dedup();
    let expected: i64 =
        state
            .db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM wishlist", [], |row| row.get(0))?;
    if ids.len() as i64 != expected {
        return Err(AppError::BadRequest(
            "Wishlist order must include every game exactly once.".into(),
        ));
    }
    let mut conn = state.db.lock().unwrap();
    let tx = conn.transaction()?;
    for (position, id) in input.ids.iter().enumerate() {
        if tx.execute(
            "UPDATE wishlist SET sort_order = ?1 WHERE igdb_id = ?2",
            rusqlite::params![position as i64, id],
        )? != 1
        {
            return Err(AppError::BadRequest(
                "Wishlist contains an unknown game.".into(),
            ));
        }
    }
    tx.commit()?;
    Ok(StatusCode::NO_CONTENT)
}

fn persist(db: &crate::db::Db, game: &WishlistGame) -> AppResult<()> {
    let json = serde_json::to_string(game)
        .map_err(|_| AppError::Internal("Could not save the game.".into()))?;
    db.lock().unwrap().execute(
        "INSERT INTO wishlist (igdb_id, game_json, sort_order)
         VALUES (?1, ?2, COALESCE((SELECT MAX(sort_order) + 1 FROM wishlist), 1))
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

    #[test]
    fn extracts_only_valid_steam_app_ids_from_saved_links() {
        assert_eq!(
            steam_app_id(Some("https://store.steampowered.com/app/620/Portal_2/")),
            Some(620)
        );
        assert_eq!(steam_app_id(Some("https://example.com/app/620/")), None);
        assert_eq!(steam_app_id(Some("not a url")), None);
    }

    #[test]
    fn catalog_initializes_a_shared_igdb_request_limiter() {
        let catalog = Catalog::new(None).unwrap();
        assert!(catalog.igdb_last_request.try_lock().unwrap().is_none());
    }

    #[test]
    fn extracts_unique_game_ids_from_the_current_steam_wishlist_page() {
        let page = concat!(
            "<a href=\"https://store.steampowered.com/app/620/Portal_2\">Portal 2</a>",
            "<a href=\"https://store.steampowered.com/app/620/Portal_2\">Portal 2</a>",
            "<a href=\"https://store.steampowered.com/app/570/Dota_2\">Dota 2</a>",
            "<a href=\"https://store.steampowered.com/app/not-a-game\">Bad</a>"
        );
        assert_eq!(steam_wishlist_app_ids(page), vec![570, 620]);
    }

    #[test]
    fn extracts_a_steam_id_from_the_public_wishlist_page() {
        assert_eq!(
            steam_profile_id("profile: 76561198012345678"),
            Some("76561198012345678".into())
        );
        assert_eq!(steam_profile_id("profile: 1234"), None);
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

        let response = router.clone().oneshot(request("GET", "/api/dashboard/overview")).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["wishlistCount"], 1);

        let response = router
            .clone()
            .oneshot(request("GET", "/api/wishlist/settings"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["enabled"],
            false
        );

        let response = router
            .clone()
            .oneshot(request("DELETE", "/api/wishlist/72"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router.clone().oneshot(request("GET", "/api/dashboard/overview")).await.unwrap();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["wishlistCount"], 0);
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
