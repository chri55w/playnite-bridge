const DASHBOARD_HTML: &str = include_str!("../static/index.html");
const DASHBOARD_JS: &str = include_str!("../static/app.js");
const DASHBOARD_CSS: &str = include_str!("../static/style.css");

#[test]
fn cover_size_control_is_shipped_with_the_library_toolbar() {
    assert!(DASHBOARD_HTML.contains("id=\"cover-size-control\""));
    assert!(DASHBOARD_HTML.contains("id=\"cover-size\" type=\"range\" min=\"110\" max=\"260\" step=\"10\" value=\"150\""));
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
