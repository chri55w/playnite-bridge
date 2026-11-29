const DASHBOARD_HTML: &str = include_str!("../static/index.html");
const DASHBOARD_JS: &str = include_str!("../static/app.js");
const DASHBOARD_CSS: &str = include_str!("../static/style.css");

fn css_rule(selector: &str) -> &str {
    DASHBOARD_CSS
        .split_once(selector)
        .and_then(|(_, rule)| rule.split_once('}').map(|(body, _)| body))
        .expect("expected CSS rule to exist")
}

#[test]
fn cover_size_control_is_shipped_with_the_library_toolbar() {
    assert!(DASHBOARD_HTML.contains("id=\"cover-size-control\""));
    assert!(DASHBOARD_HTML.contains(
        "id=\"cover-size\" type=\"range\" min=\"110\" max=\"260\" step=\"10\" value=\"150\""
    ));
    assert!(DASHBOARD_HTML.contains("id=\"cover-size-value\""));
}

#[test]
fn cover_size_preference_updates_the_cover_grid_only() {
    assert!(DASHBOARD_JS.contains("localStorage.getItem('playnite-cover-size')"));
    assert!(DASHBOARD_JS.contains("localStorage.setItem('playnite-cover-size', size)"));
    assert!(DASHBOARD_JS.contains("style.setProperty('--cover-card-min-width', `${size}px`)"));
    assert!(DASHBOARD_JS.contains("cover-size-control').hidden = gamesView !== 'covers'"));
    assert!(DASHBOARD_CSS.contains("minmax(var(--cover-card-min-width, 150px), 1fr)"));
}

#[test]
fn sync_log_uses_the_available_dashboard_height() {
    assert!(css_rule("#page-sync-log.active {").contains("display: flex;"));
    assert!(css_rule("#page-sync-log .card {").contains("flex: 1;"));
    let log_body = css_rule("#page-sync-log .card-body.no-pad {");
    assert!(log_body.contains("max-height: none;"));
    assert!(log_body.contains("overflow: auto;"));
}

#[test]
fn library_uses_the_available_dashboard_height() {
    assert!(css_rule("#page-games.active {").contains("display: flex;"));
    assert!(css_rule("#page-games .card {").contains("flex: 1;"));
    assert!(css_rule("#page-games .library-scroll {").contains("max-height: none;"));
}

#[test]
fn library_loads_additional_pages_when_the_initial_page_cannot_scroll() {
    assert!(DASHBOARD_JS.contains("function loadMoreGamesIfViewportHasSpace()"));
    assert!(DASHBOARD_JS.contains("if (container.clientHeight === 0) return;"));
    assert!(DASHBOARD_JS.contains("container.scrollHeight <= container.clientHeight + 100"));
    assert!(DASHBOARD_JS.contains("requestAnimationFrame(() => loadGames(false))"));
    assert!(
        DASHBOARD_JS.contains("window.addEventListener('resize', loadMoreGamesIfViewportHasSpace)")
    );
}

#[test]
fn library_ships_the_requested_filter_controls() {
    for control in [
        "game-genre-filter",
        "game-tag-filter",
        "game-played-filter",
        "game-hltb-filter",
        "game-show-hidden",
    ] {
        assert!(DASHBOARD_HTML.contains(control), "missing {control}");
    }
    assert!(DASHBOARD_JS.contains("params.set('include_hidden'"));
    assert!(DASHBOARD_JS.contains("params.set('played', played)"));
    assert!(DASHBOARD_JS.contains("params.set('hltb', hltb)"));
    assert!(DASHBOARD_JS.contains("api('/games/filters')"));
}

#[test]
fn library_can_save_and_restore_named_views() {
    assert!(DASHBOARD_HTML.contains("id=\"game-saved-view\""));
    assert!(DASHBOARD_HTML.contains("id=\"games-save-view\""));
    assert!(DASHBOARD_HTML.contains("id=\"games-delete-view\""));
    assert!(DASHBOARD_JS.contains("playnite-library-saved-views"));
    assert!(DASHBOARD_JS.contains("function currentLibraryViewState()"));
    assert!(DASHBOARD_JS.contains("async function applySavedLibraryView()"));
    assert!(DASHBOARD_JS.contains("function deleteSavedLibraryView()"));
}

#[test]
fn library_can_pick_a_random_game_with_the_current_filters() {
    assert!(DASHBOARD_HTML.contains("id=\"games-pick-random\""));
    assert!(DASHBOARD_JS.contains("async function pickRandomGame()"));
    assert!(DASHBOARD_JS.contains("gamesQuery(1, 0)"));
    assert!(DASHBOARD_JS.contains("Math.floor(Math.random() * firstPage.total)"));
    assert!(DASHBOARD_JS.contains("openGameDetail(game.id)"));
}

#[test]
fn library_toolbar_separates_filters_from_view_actions() {
    assert!(DASHBOARD_HTML.contains("class=\"library-filter-controls\""));
    assert!(DASHBOARD_HTML.contains("class=\"library-toolbar-actions\""));
    assert!(css_rule(".library-filter-controls {").contains("grid-template-columns: repeat(6"));
    assert!(css_rule(".library-toolbar-actions {").contains("justify-content: flex-end;"));
    assert!(DASHBOARD_CSS.contains(".cover-size-control[hidden] { display: none; }"));
}

#[test]
fn library_list_includes_how_long_to_beat_main_story_time() {
    assert!(DASHBOARD_HTML.contains("<th style=\"width:100px\">HLTB</th>"));
    assert!(DASHBOARD_JS.contains("formatHours(g.hltb?.mainStory)"));
}

#[test]
fn wishlist_ships_cover_art_lowest_price_and_store_filter_controls() {
    assert!(DASHBOARD_JS.contains("wishlist-game-cover"));
    assert!(DASHBOARD_JS.contains("game.currentPrice"));
    assert!(DASHBOARD_HTML.contains("id=\"wishlist-pricing-settings\""));
    assert!(DASHBOARD_HTML.contains("id=\"wishlist-shops\""));
    assert!(DASHBOARD_JS.contains("api('/wishlist/settings'"));
    assert!(css_rule(".wishlist-game {").contains("grid-template-columns"));
}

#[test]
fn wishlist_ships_import_ordering_and_multiple_store_prices() {
    assert!(DASHBOARD_HTML.contains("id=\"wishlist-add-button\""));
    assert!(DASHBOARD_HTML.contains("id=\"wishlist-refresh-prices\""));
    assert!(DASHBOARD_HTML.contains("id=\"wishlist-hide-unreleased\""));
    assert!(DASHBOARD_JS.contains("function applyWishlistFilters()"));
    assert!(DASHBOARD_CSS.contains(".wishlist-game[hidden] { display: none; }"));
    assert!(DASHBOARD_JS.contains("function renderWishlistPreview(game)"));
    assert!(DASHBOARD_HTML.contains("id=\"wishlist-steam-import\""));
    assert!(DASHBOARD_JS.contains("/wishlist/import-steam"));
    assert!(DASHBOARD_JS.contains("wishlist-import-progress"));
    assert!(DASHBOARD_JS.contains("/wishlist/order"));
    assert!(DASHBOARD_JS.contains("const setDropTarget = target"));
    assert!(DASHBOARD_CSS.contains(".wishlist-game.drop-before::before"));
    assert!(DASHBOARD_JS.contains("wishlist-search-cover"));
    assert!(DASHBOARD_JS.contains("wishlist-search-meta"));
    assert!(DASHBOARD_CSS.contains(".wishlist-search-result { display: flex;"));
    assert!(DASHBOARD_JS.contains("game.storePrices.slice(0, 3)"));
    assert!(DASHBOARD_JS.contains("function iconForStore(shop, url)"));
    assert!(DASHBOARD_JS.contains("function renderIcon(url, className)"));
    assert!(DASHBOARD_JS.contains("wishlist-lowest-price"));
    assert!(DASHBOARD_JS.contains("const DEAL_ICONS"));
    assert!(DASHBOARD_JS.contains("function wishlistDeal(game)"));
    assert!(DASHBOARD_JS.contains("Number(current.cut) > 0"));
    assert!(DASHBOARD_JS.contains("game.storePrices?.[0] || game.currentPrice"));
    assert!(DASHBOARD_JS.contains("row.append(dragHandle, open, owned, price"));
    assert!(DASHBOARD_CSS.contains(".wishlist-owned-slot { display: grid; width: 36px;"));
    assert!(DASHBOARD_JS.contains("https://isthereanydeal.com/search/?q="));
    assert!(DASHBOARD_CSS.contains(".wishlist-itad-link { display: grid;"));
    assert!(DASHBOARD_JS.contains("const ITAD_ICON"));
    assert!(DASHBOARD_JS.contains("icons/discord.svg"));
    assert!(DASHBOARD_JS.contains("icons/instagram.svg"));
    assert!(DASHBOARD_JS.contains("icons/epicgames.svg"));
    assert!(DASHBOARD_JS.contains("icons/fandom.svg"));
    assert!(DASHBOARD_JS.contains("function iconForUrl(url)"));
    assert!(DASHBOARD_JS.contains("function iconForStore(shop, url)"));
    assert!(DASHBOARD_JS.contains("function renderIcon(url, className)"));
    assert!(DASHBOARD_JS.contains("new URL(url).origin}/favicon.ico"));
    assert!(DASHBOARD_JS.contains("icons/hltb.svg"));
    assert!(DASHBOARD_JS.contains("icons/itad.svg"));
    assert!(DASHBOARD_CSS.contains(".wishlist-deal-historic"));
    assert!(DASHBOARD_HTML.contains("Within 15% of low"));
    assert!(DASHBOARD_CSS.contains("flex-direction: column"));
    assert!(DASHBOARD_CSS.contains(".wishlist-page-actions { display: flex; gap: 8px; }"));
    assert!(DASHBOARD_HTML.contains("Stores and price priority"));
    assert!(DASHBOARD_JS.contains("their order sets price priority"));
    assert!(DASHBOARD_JS.contains("Set store filters and priority now"));
    assert!(DASHBOARD_JS.contains("const priority = new Map(settings.allowedShopIds"));
    assert!(DASHBOARD_CSS.contains(".wishlist-dialog-card {"));
}

#[test]
fn game_detail_ships_richer_metadata_and_navigation_controls() {
    assert!(DASHBOARD_JS.contains("function renderRichGameText(value)"));
    assert!(DASHBOARD_JS.contains("game-detail-hero"));
    assert!(DASHBOARD_JS.contains("g.installations"));
    assert!(DASHBOARD_JS.contains("detailFilterChip('genre'"));
    assert!(DASHBOARD_JS.contains("data-library-filter"));
    assert!(DASHBOARD_JS.contains("await loadGameFilterOptions();"));
    assert!(DASHBOARD_JS.contains("gameLinkIcon(link)"));
    assert!(DASHBOARD_JS.contains("function iconForUrl(url)"));
    assert!(DASHBOARD_JS.contains("detail-service-icon"));
    assert!(DASHBOARD_JS.contains("DEFAULT_ICON"));
    assert!(DASHBOARD_JS.contains("hltb-progress"));
    assert!(DASHBOARD_CSS.contains(".game-detail-hero {"));
    assert!(DASHBOARD_CSS.contains(".detail-chip {"));
}
