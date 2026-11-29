// ═══ Playnite Sync Dashboard ═══

const BASE = '/api';

async function api(path, opts = {}) {
    const res = await fetch(`${BASE}${path}`, {
        ...opts,
        headers: { 'Content-Type': 'application/json', ...opts.headers },
    });
    if (!res.ok) {
        const body = await res.json().catch(() => null);
        throw new Error(body?.error || `${res.status} ${res.statusText}`);
    }
    if (res.status === 204) return;
    return res.json();
}

// ═══ Navigation ═══

document.querySelectorAll('.nav-item').forEach(btn => {
    btn.addEventListener('click', () => {
        document.querySelectorAll('.nav-item').forEach(b => b.classList.remove('active'));
        document.querySelectorAll('.page').forEach(p => p.classList.remove('active'));
        detailRequest++;
        btn.classList.add('active');
        const page = btn.dataset.page;
        document.getElementById(`page-${page}`).classList.add('active');

        const loaders = {
            overview: loadOverview,
            games: loadGames,
            wishlist: loadWishlist,
            'sync-log': loadSyncLog,
            settings: loadSettings,
        };
        loaders[page]?.();
    });
});

// ═══ Helpers ═══

function esc(str) {
    if (!str) return '';
    const d = document.createElement('div');
    d.textContent = str;
    return d.innerHTML;
}

function timeAgo(iso) {
    if (!iso) return '<span style="color:var(--text-muted)">—</span>';
    const diff = Date.now() - new Date(iso).getTime();
    const mins = Math.floor(diff / 60000);
    if (mins < 0) return 'just now';
    if (mins < 1) return 'just now';
    if (mins < 60) return `${mins}m ago`;
    const hrs = Math.floor(mins / 60);
    if (hrs < 24) return `${hrs}h ago`;
    const days = Math.floor(hrs / 24);
    return `${days}d ago`;
}

function formatHours(seconds) {
    if (!seconds || seconds === 0) return '<span style="color:var(--text-muted)">—</span>';
    const h = seconds / 3600;
    if (h < 1) return `${Math.round(h * 60)}m`;
    if (h < 100) return `${h.toFixed(1)}h`;
    return `${Math.round(h).toLocaleString()}h`;
}

function clientStatusDot(lastSeen) {
    if (!lastSeen) return '<span class="dot dot-offline"></span>';
    const diff = Date.now() - new Date(lastSeen).getTime();
    const mins = diff / 60000;
    if (mins < 5) return '<span class="dot dot-online"></span>';
    if (mins < 60) return '<span class="dot dot-stale"></span>';
    return '<span class="dot dot-offline"></span>';
}

function dirBadge(dir) {
    return `<span class="badge badge-${dir}">${dir.toUpperCase()}</span>`;
}

function statusBadge(status) {
    return `<span class="badge badge-${status}">${status}</span>`;
}

function toast(msg) {
    const el = document.getElementById('toast');
    el.textContent = msg;
    el.classList.add('show');
    setTimeout(() => el.classList.remove('show'), 2200);
}

// ═══ Overview ═══

async function loadOverview() {
    try {
        const data = await api('/dashboard/overview');

        document.getElementById('stat-games').textContent = data.totalGames.toLocaleString();
        document.getElementById('stat-wishlist').textContent = data.wishlistCount.toLocaleString();
        document.getElementById('stat-clients').textContent = data.totalClients;
        document.getElementById('stat-playtime').textContent = Math.round(data.totalPlaytimeHours).toLocaleString();
        document.getElementById('stat-syncs').textContent = data.recentSyncs.length;

        // Sidebar
        document.getElementById('sidebar-games').textContent = data.totalGames.toLocaleString();
        document.getElementById('sidebar-clients').textContent = data.totalClients;

        // Server status
        const ss = document.getElementById('server-status');
        ss.className = 'server-status online';
        ss.querySelector('.status-text').textContent = 'ONLINE';

        // Pending approvals
        try {
            const pending = await api('/clients/pending');
            const pendSec = document.getElementById('pending-section');
            if (pending.length > 0) {
                pendSec.style.display = 'block';
                document.getElementById('pending-overview').innerHTML = pending.map(c => `
                    <tr>
                        <td style="font-weight:500;color:var(--amber)">${esc(c.name)}</td>
                        <td>${timeAgo(c.created_at || c.createdAt)}</td>
                        <td style="text-align:right">
                            <button class="btn-pag" style="color:var(--green);border-color:var(--green)" onclick="approveClient('${c.id}')">Approve</button>
                            <button class="btn-pag" style="color:var(--red);border-color:var(--red);margin-left:4px" onclick="rejectClient('${c.id}')">Reject</button>
                        </td>
                    </tr>
                `).join('');
            } else {
                pendSec.style.display = 'none';
            }
        } catch(_) {}

        // Clients
        const clientsTbody = document.getElementById('clients-overview');
        const clientsEmpty = document.getElementById('clients-empty');
        if (data.clients.length === 0) {
            clientsTbody.innerHTML = '';
            clientsEmpty.style.display = 'flex';
        } else {
            clientsEmpty.style.display = 'none';
            clientsTbody.innerHTML = data.clients.map(c => `
                <tr>
                    <td>${esc(c.name)}</td>
                    <td style="font-family:var(--font-mono);font-size:11px">${c.gameCount}</td>
                    <td>${timeAgo(c.lastSync)}</td>
                    <td>${clientStatusDot(c.lastSync)}</td>
                    <td><button class="btn-pag" style="color:var(--red);border-color:var(--red);font-size:10px" onclick="removeClient('${c.id}')">Remove</button></td>
                </tr>
            `).join('');
        }

        // Sources
        const sourcesEl = document.getElementById('sources-chart');
        const sourcesEmpty = document.getElementById('sources-empty');
        if (data.topSources.length === 0) {
            sourcesEl.innerHTML = '';
            sourcesEmpty.style.display = 'flex';
        } else {
            sourcesEmpty.style.display = 'none';
            const max = Math.max(...data.topSources.map(s => s.count), 1);
            sourcesEl.innerHTML = data.topSources.slice(0, 8).map(s => `
                <div class="source-row">
                    <span class="source-name" title="${esc(s.source)}">${esc(s.source)}</span>
                    <div class="source-bar-track">
                        <div class="source-bar-fill" style="width:${(s.count / max * 100).toFixed(1)}%"></div>
                    </div>
                    <span class="source-count">${s.count}</span>
                </div>
            `).join('');
        }

        // Recent syncs
        const syncTbody = document.getElementById('recent-syncs');
        const activityEmpty = document.getElementById('activity-empty');
        if (data.recentSyncs.length === 0) {
            syncTbody.innerHTML = '';
            activityEmpty.style.display = 'flex';
        } else {
            activityEmpty.style.display = 'none';
            syncTbody.innerHTML = data.recentSyncs.slice(0, 6).map(s => `
                <tr>
                    <td>${esc(s.clientName)}</td>
                    <td style="font-family:var(--font-mono);font-size:11px">${s.entityType}</td>
                    <td>${dirBadge(s.direction)}</td>
                    <td style="font-family:var(--font-mono);font-size:11px">${s.recordCount ?? '—'}</td>
                    <td>${statusBadge(s.status)}</td>
                    <td style="color:var(--text-dim)">${timeAgo(s.startedAt)}</td>
                </tr>
            `).join('');
        }
    } catch (e) {
        const ss = document.getElementById('server-status');
        ss.className = 'server-status offline';
        ss.querySelector('.status-text').textContent = 'OFFLINE';
        console.error('Overview load failed:', e);
    }
}

// ═══ Clients ═══

async function loadClients() {
    try {
        // Load pending clients
        const pending = await api('/clients/pending');
        const pendingEl = document.getElementById('pending-clients');
        if (pending.length > 0) {
            pendingEl.style.display = 'block';
            document.getElementById('pending-tbody').innerHTML = pending.map(c => `
                <tr>
                    <td style="font-weight:500;color:var(--amber)">${esc(c.name)}</td>
                    <td style="font-size:11px;color:var(--text-dim)">${c.playnite_version || c.playniteVersion || '—'}</td>
                    <td>${timeAgo(c.created_at || c.createdAt)}</td>
                    <td>
                        <button class="btn-pag" style="color:var(--green);border-color:var(--green)" onclick="approveClient('${c.id}')">Approve</button>
                        <button class="btn-pag" style="color:var(--red);border-color:var(--red);margin-left:4px" onclick="rejectClient('${c.id}')">Reject</button>
                    </td>
                </tr>
            `).join('');
        } else {
            pendingEl.style.display = 'none';
        }

        // Load active clients
        const clients = await api('/clients');
        const active = clients.filter(c => c.status === 'active');
        const countEl = document.getElementById('clients-count');
        countEl.textContent = `${active.length}${pending.length ? ` + ${pending.length} pending` : ''}`;

        const tbody = document.getElementById('clients-table');
        const empty = document.getElementById('clients-page-empty');

        if (active.length === 0 && pending.length === 0) {
            tbody.innerHTML = '';
            empty.style.display = 'flex';
        } else {
            empty.style.display = 'none';
            tbody.innerHTML = active.map(c => `
                <tr>
                    <td>${clientStatusDot(c.last_seen || c.lastSeen)}</td>
                    <td style="font-weight:500;color:var(--text-bright)">${esc(c.name)}</td>
                    <td style="font-family:var(--font-mono);font-size:11px;color:var(--text-dim)">${c.ip_address || c.ipAddress || '—'}</td>
                    <td style="font-size:11px;color:var(--text-dim)">${c.playnite_version || c.playniteVersion || '—'}</td>
                    <td style="font-family:var(--font-mono);font-size:11px">${c.game_count || c.gameCount || 0}</td>
                    <td>${timeAgo(c.last_seen || c.lastSeen)}</td>
                    <td>${timeAgo(c.last_sync || c.lastSync)}</td>
                    <td><code style="font-size:10px;color:var(--text-muted)" title="${c.id}">${c.id.slice(0, 8)}</code></td>
                </tr>
            `).join('');
        }
    } catch (e) {
        console.error('Clients load failed:', e);
    }
}

async function approveClient(id) {
    try {
        // Dashboard runs on the same host as backend — use internal approve endpoint
        await fetch(`${BASE}/clients/${id}/dashboard-approve`, { method: 'POST' });
        toast('Client approved');
        loadOverview();
    } catch (e) {
        toast('Approve failed: ' + e.message);
    }
}

async function removeClient(id) {
    if (!confirm('Remove this client?')) return;
    try {
        await fetch(`${BASE}/clients/${id}/dashboard-remove`, { method: 'POST' });
        toast('Client removed');
        loadOverview();
    } catch (e) { toast('Failed: ' + e.message); }
}

async function rejectClient(id) {
    try {
        await fetch(`${BASE}/clients/${id}/dashboard-reject`, { method: 'POST' });
        toast('Client rejected');
        loadOverview();
    } catch (e) {
        toast('Reject failed: ' + e.message);
    }
}

// ═══ Games / Library (infinite scroll) ═══

let gamesOffset = 0;
const gamesLimit = 50;
let gamesTotalCount = 0;
let gamesLoading = false;
let gamesAllLoaded = false;
let gamesView = localStorage.getItem('playnite-library-view') === 'list' ? 'list' : 'covers';
let gameFilterOptionsLoading = false;
const savedViewsStorageKey = 'playnite-library-saved-views';
const coverSizeDefault = 150;
const coverSizeMin = 110;
const coverSizeMax = 260;

function getCoverSize() {
    const stored = Number.parseInt(localStorage.getItem('playnite-cover-size'), 10);
    return Number.isFinite(stored) ? Math.min(coverSizeMax, Math.max(coverSizeMin, stored)) : coverSizeDefault;
}

function setCoverSize(value, persist = true) {
    const size = Math.min(coverSizeMax, Math.max(coverSizeMin, Number.parseInt(value, 10) || coverSizeDefault));
    document.documentElement.style.setProperty('--cover-card-min-width', `${size}px`);
    document.getElementById('cover-size').value = size;
    document.getElementById('cover-size-value').textContent = `${size}px`;
    if (persist) localStorage.setItem('playnite-cover-size', size);
}

function gameCover(g) {
    const url = g.coverHash ? `${BASE}/images/${encodeURIComponent(g.coverHash)}` : g.coverUrl;
    const image = url
        ? `<img src="${escAttribute(url)}" alt="" loading="lazy" onerror="this.parentElement.classList.add('game-cover-missing');this.remove()">`
        : '';
    const initial = esc((g.name || '?').trim().charAt(0).toUpperCase());
    return `<div class="game-cover">${image}<span class="game-cover-placeholder">${initial}</span></div>`;
}

function gameCard(g) {
    return `<article class="game-card game-open" tabindex="0" role="button" data-game-id="${esc(g.id)}" aria-label="View ${esc(g.name)}" title="${esc(g.name)}">
        ${gameCover(g)}
        <div class="game-card-body">
            <div class="game-card-title">${esc(g.name)}</div>
            <div class="game-card-meta">
                ${g.source ? `<span class="badge badge-source">${esc(g.source)}</span>` : ''}
                <span>${formatHours(g.playtime)}</span>
            </div>
        </div>
    </article>`;
}

function gameListRow(g) {
    return `<tr class="game-open" tabindex="0" role="button" data-game-id="${esc(g.id)}" aria-label="View ${esc(g.name)}">
        <td style="font-weight:500;color:var(--text-bright)">${esc(g.name)}</td>
        <td>${g.source ? `<span class="badge badge-source">${esc(g.source)}</span>` : '<span style="color:var(--text-muted)">—</span>'}</td>
        <td style="font-family:var(--font-mono);font-size:11px">${formatHours(g.playtime)}</td>
        <td style="font-family:var(--font-mono);font-size:11px">${formatHours(g.hltb?.mainStory)}</td>
        <td style="font-size:11px">${timeAgo(g.lastActivity)}</td>
        <td style="font-size:11px;color:var(--text-dim)">${esc(g.completionStatus) || '—'}</td>
    </tr>`;
}

let detailRequest = 0;
let detailOrigin = 'games';

function escAttribute(value) {
    return esc(value).replaceAll('"', '&quot;');
}

function showDetailPage(origin) {
    detailOrigin = origin;
    document.getElementById(`page-${origin}`).classList.remove('active');
    document.getElementById('page-game-detail').classList.add('active');
    const back = document.getElementById('game-detail-back');
    back.textContent = origin === 'wishlist' ? '← Wishlist' : '← Library';
    back.focus();
}

function renderGameDetailLegacy(g, container) {
    const fields = [
        ['Source', g.source], ['Status', g.completionStatus],
        ['Genres', (g.genres || []).join(', ')], ['Tags', (g.tags || []).join(', ')],
        ['Platforms', (g.platforms || []).join(', ')], ['Developers', (g.developers || []).join(', ')],
        ['Publishers', (g.publishers || []).join(', ')], ['Release date', g.releaseDate],
    ];
    const links = [
        ...(g.links || []),
        { name: 'HowLongToBeat', url: g.hltb?.url },
        { name: 'IGDB', url: g.igdbUrl },
        { name: 'Steam', url: g.steamUrl },
        { name: 'IsThereAnyDeal', url: g.dealUrl },
    ].filter(link => {
        try { return ['http:', 'https:'].includes(new URL(link.url).protocol); }
        catch (_) { return false; }
    });
    const playtime = g.playtime == null ? '' : `<div><dt>Playtime</dt><dd>${formatHours(g.playtime)}</dd></div>`;
    const hltb = g.hltb;
    const hltbFields = hltb ? [
        ['HowLongToBeat · Main story', hltb.mainStory ? formatHours(hltb.mainStory) : '—'],
        ['HowLongToBeat · Main + extras', hltb.mainExtra ? formatHours(hltb.mainExtra) : '—'],
        ['HowLongToBeat · Completionist', hltb.completionist ? formatHours(hltb.completionist) : '—'],
    ] : [];
    container.innerHTML = `<div class="game-detail-layout"><div class="game-detail-cover">${gameCover(g)}</div><div class="game-detail-content">
        <h2>${esc(g.name)}</h2><dl class="game-detail-fields">${playtime}${fields.concat(hltbFields).filter(([, value]) => value).map(([label, value]) => `<div><dt>${label}</dt><dd>${esc(value)}</dd></div>`).join('')}</dl>
        ${g.description ? `<h3>Description</h3><div class="game-detail-text">${esc(g.description)}</div>` : ''}
        ${g.notes ? `<h3>Notes</h3><div class="game-detail-text">${esc(g.notes)}</div>` : ''}
        ${links.length ? `<h3>Links</h3><ul>${links.map(link => `<li><a href="${escAttribute(link.url)}" target="_blank" rel="noopener noreferrer">${esc(link.name || link.url)}</a></li>`).join('')}</ul>` : ''}
        </div></div>`;
}

function formatBytes(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return '';
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    const unit = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
    return `${(bytes / (1024 ** unit)).toFixed(unit > 2 ? 1 : 0)} ${units[unit]}`;
}

function renderRichGameText(value) {
    const parsed = new DOMParser().parseFromString(value, 'text/html');
    const blocked = new Set(['SCRIPT', 'STYLE', 'IMG', 'IFRAME', 'OBJECT', 'EMBED', 'VIDEO', 'AUDIO']);
    const allowed = new Set(['P', 'BR', 'STRONG', 'B', 'EM', 'I', 'U', 'S', 'DEL', 'UL', 'OL', 'LI', 'BLOCKQUOTE', 'H1', 'H2', 'H3', 'H4']);
    const walk = node => {
        if (node.nodeType === Node.TEXT_NODE) return esc(node.nodeValue);
        if (node.nodeType !== Node.ELEMENT_NODE || blocked.has(node.tagName)) return '';
        const children = [...node.childNodes].map(walk).join('');
        if (node.tagName === 'A') {
            try {
                const href = new URL(node.getAttribute('href'), window.location.href);
                if (['http:', 'https:'].includes(href.protocol)) {
                    return `<a href="${escAttribute(href.href)}" target="_blank" rel="noopener noreferrer">${children}</a>`;
                }
            } catch (_) { /* Keep text from malformed or unsafe links. */ }
            return children;
        }
        if (allowed.has(node.tagName)) {
            const tag = node.tagName.toLowerCase();
            return tag === 'br' ? '<br>' : `<${tag}>${children}</${tag}>`;
        }
        return children;
    };
    return [...parsed.body.childNodes].map(walk).join('');
}

function detailFilterChip(type, value) {
    return `<button class="detail-chip" type="button" data-library-filter="${type}" data-library-value="${escAttribute(value)}">${esc(value)}</button>`;
}

const SERVICE_ICON_URLS = {
    steam: 'icons/steam.svg', hltb: 'icons/hltb.svg', itad: 'icons/itad.svg', igdb: 'icons/igdb.svg',
    discord: 'icons/discord.svg',
    instagram: 'icons/instagram.svg',
    epic: 'icons/epicgames.svg',
    fandom: 'icons/fandom.svg',
};

const STORE_ICON_URLS = {
    steam: 'https://store.steampowered.com/favicon.ico',
    'gog.com': 'https://www.gog.com/favicon.ico',
    gog: 'https://www.gog.com/favicon.ico',
    'epic games store': 'https://cdn.simpleicons.org/epicgames/ffffff',
    'epic game store': 'https://cdn.simpleicons.org/epicgames/ffffff',
    'epic games': 'https://cdn.simpleicons.org/epicgames/ffffff',
    epic: 'https://cdn.simpleicons.org/epicgames/ffffff',
    'humble bundle': 'https://cdn.simpleicons.org/humblebundle/ffffff',
    'humble store': 'https://cdn.simpleicons.org/humblebundle/ffffff',
    humble: 'https://cdn.simpleicons.org/humblebundle/ffffff',
    fanatical: 'https://www.fanatical.com/favicon.ico',
    'green man gaming': 'https://www.google.com/s2/favicons?domain=greenmangaming.com&sz=64',
    greenmangaming: 'https://www.google.com/s2/favicons?domain=greenmangaming.com&sz=64',
    gamesplanet: 'https://us.gamesplanet.com/favicon.ico',
    gamersgate: 'https://www.gamersgate.com/favicon.ico',
    'microsoft store': 'https://www.microsoft.com/favicon.ico',
    xbox: 'https://www.xbox.com/favicon.ico',
    'ea app': 'https://www.ea.com/favicon.ico',
    'ea store': 'https://www.ea.com/favicon.ico',
    ea: 'https://www.ea.com/favicon.ico',
    ubisoft: 'https://store.ubisoft.com/favicon.ico',
    'ubisoft store': 'https://store.ubisoft.com/favicon.ico',
};

const DEFAULT_ICON = '<svg class="icon-fallback" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20m6.9 9h-3.02a15.7 15.7 0 0 0-1.3-5.04A8.03 8.03 0 0 1 18.9 11M12 4c.83 1.2 1.44 2.52 1.8 4H10.2c.36-1.48.97-2.8 1.8-4M9.42 5.96A15.7 15.7 0 0 0 8.12 11H5.1a8.03 8.03 0 0 1 4.32-5.04M5.1 13h3.02a15.7 15.7 0 0 0 1.3 5.04A8.03 8.03 0 0 1 5.1 13m6.9 7c-.83-1.2-1.44-2.52-1.8-4h3.6c-.36 1.48-.97 2.8-1.8 4m2.58-1.96A15.7 15.7 0 0 0 15.88 13h3.02a8.03 8.03 0 0 1-4.32 5.04M10 13h4c-.08 1.1-.3 2.12-.6 3h-2.8c-.3-.88-.52-1.9-.6-3m0-2c.08-1.1.3-2.12.6-3h2.8c.3.88.52 1.9.6 3z"/></svg>';

function iconForUrl(url) {
    const host = new URL(url).hostname.toLowerCase();
    const isDomain = domain => host === domain || host.endsWith(`.${domain}`);
    if (host.includes('steampowered.com')) return SERVICE_ICON_URLS.steam;
    if (host.includes('howlongtobeat.com')) return SERVICE_ICON_URLS.hltb;
    if (host.includes('isthereanydeal.com')) return SERVICE_ICON_URLS.itad;
    if (host.includes('igdb.com')) return SERVICE_ICON_URLS.igdb;
    if (host.includes('twitch.tv')) return 'icons/twitch.svg';
    if (host.includes('reddit.com')) return 'icons/reddit.svg';
    if (host.includes('bsky.app') || host.includes('bluesky')) return 'icons/bluesky.svg';
    if (host.includes('facebook.com')) return 'icons/facebook.svg';
    if (isDomain('x.com') || isDomain('twitter.com')) return 'icons/x.svg';
    if (host.includes('youtube.com') || host.includes('youtu.be')) return 'icons/youtube.svg';
    if (host.includes('wikipedia.org')) return 'icons/wikipedia.svg';
    if (host.includes('gog.com')) return 'icons/gog.svg';
    if (host.includes('playstation.com')) return 'icons/playstation.svg';
    if (host === 'xbox.com' || host.endsWith('.xbox.com')) return 'icons/xbox.svg';
    if (host === 'nintendo.com' || host.endsWith('.nintendo.com') || host === 'nintendo.co.uk' || host.endsWith('.nintendo.co.uk')) return 'icons/nintendo.svg';
    if (host.includes('discord.com') || host.includes('discord.gg')) return SERVICE_ICON_URLS.discord;
    if (host.includes('instagram.com')) return SERVICE_ICON_URLS.instagram;
    if (host.includes('epicgames.com')) return SERVICE_ICON_URLS.epic;
    if (host.includes('fandom.com') || host.includes('wikia.com')) return SERVICE_ICON_URLS.fandom;
    return `${new URL(url).origin}/favicon.ico`;
}

function iconForStore(shop, url) {
    const name = shop.trim().toLowerCase();
    if (name === 'steam') return 'icons/steam.svg';
    if (name === 'gog' || name === 'gog.com') return 'icons/gog.svg';
    if (name.includes('epic')) return 'icons/epicgames.svg';
    if (STORE_ICON_URLS[name]) return STORE_ICON_URLS[name];
    try { return url ? iconForUrl(url) : null; } catch (_) { return null; }
}

const DEAL_ICONS = {
    historic: '<path d="M7 4V2h10v2h3v6a4 4 0 0 1-4 4h-1.35A3.5 3.5 0 0 1 12 16a3.5 3.5 0 0 1-2.65-2H8a4 4 0 0 1-4-4V4h3Zm-1 2v4a2 2 0 0 0 2 2h.8A12 12 0 0 1 8 8V6H6Zm12 0h-2v2a12 12 0 0 1-.8 4h.8a2 2 0 0 0 2-2V6Zm-8-2v4c0 2.2.73 4.26 2 5.47A8.05 8.05 0 0 0 14 8V4h-4Zm0 18v-2h2v-3h2v3h3v2H7v-2h3Z"/>',
    great: '<path d="M12 2a10 10 0 1 0 10 10A10 10 0 0 0 12 2Zm4.24 16L12 15.45 7.76 18l1.12-4.82-3.74-3.24 4.93-.42L12 5l1.93 4.52 4.93.42-3.74 3.24L16.24 18Z"/>',
};
const ITAD_ICON = '<path d="M21.41 11.58l-9-9A2 2 0 0 0 11 2H4a2 2 0 0 0-2 2v7c0 .55.22 1.05.59 1.41l9 9c.36.36.86.59 1.41.59s1.05-.22 1.41-.59l7-7c.36-.36.59-.86.59-1.41s-.22-1.05-.59-1.42M13 20.59l-9-9V4h7.59l9 9L13 20.59M6.5 5A1.5 1.5 0 1 0 6.5 8 1.5 1.5 0 0 0 6.5 5Z"/>';

function wishlistDeal(game) {
    // Highlight the price the user can actually see at the top of the row.
    const current = game.storePrices?.[0] || game.currentPrice;
    const historic = game.lowestPrice;
    if (!current || !(Number(current.cut) > 0)) return null;
    if (historic?.currency === current.currency && current.amount <= historic.amount * 1.01) return ['historic', 'Historic low'];
    if (historic?.currency === current.currency && current.amount <= historic.amount * 1.15) return ['great', 'Great deal'];
    return null;
}

function faviconImage(url, className, fallback = '') {
    const failureHandler = fallback
        ? ' onerror="this.hidden=true;this.nextElementSibling.removeAttribute(\'hidden\')"'
        : '';
    return `<img class="${className}" src="${escAttribute(url)}" alt="" aria-hidden="true" loading="lazy"${failureHandler}>${fallback}`;
}

function renderIcon(url, className) {
    const fallback = DEFAULT_ICON.replace('icon-fallback', `${className} icon-fallback`).replace('<svg ', '<svg hidden ');
    return url ? faviconImage(url, className, fallback) : fallback.replace(' hidden', '');
}

function gameLinkIcon(link) {
    const url = new URL(link.url);
    const label = link.name || url.hostname;
    const iconUrl = iconForUrl(link.url);
    const icon = renderIcon(iconUrl, 'detail-service-icon');
    return `<a class="detail-link-icon" href="${escAttribute(link.url)}" target="_blank" rel="noopener noreferrer" title="${escAttribute(label)}" aria-label="${escAttribute(label)}">${icon}<span class="sr-only">${esc(label)}</span></a>`;
}

function renderGameDetail(g, container) {
    const links = [
        ...(g.links || []), { name: 'HowLongToBeat', url: g.hltb?.url },
        { name: 'IGDB', url: g.igdbUrl }, { name: 'Steam', url: g.steamUrl },
        { name: 'IsThereAnyDeal', url: g.dealUrl },
    ].filter(link => {
        try { return ['http:', 'https:'].includes(new URL(link.url).protocol); }
        catch (_) { return false; }
    });
    const uniqueLinks = links.filter((link, index) => links.findIndex(item => item.url === link.url) === index);
    const hltb = g.hltb;
    const heroBackground = g.backgroundHash ? `${BASE}/images/${encodeURIComponent(g.backgroundHash)}` : '';
    const heroStyle = heroBackground ? ` style="--game-detail-background:url('${escAttribute(heroBackground)}')"` : '';
    const score = value => Number.isFinite(value) && value > 0 ? `${value}/100` : '—';
    const hltbProgress = hltb?.mainStory ? Math.min(100, Math.round((g.playtime || 0) / hltb.mainStory * 100)) : null;
    const metadata = [
        ['Source', g.source], ['Platforms', (g.platforms || []).join(', ')],
        ['Developers', (g.developers || []).join(', ')], ['Publishers', (g.publishers || []).join(', ')],
        ['Release date', g.releaseDate], ['Categories', (g.categories || []).join(', ')],
        ['Features', (g.features || []).join(', ')], ['Series', (g.series || []).join(', ')],
    ].filter(([, value]) => value);
    const installations = (g.installations || []).map(installation => {
        const status = !installation.known ? 'Not reported' : installation.isInstalled ? 'Installed' : 'Not installed';
        const size = installation.isInstalled && installation.installSize ? ` · ${formatBytes(installation.installSize)}` : '';
        return `<li><span>${esc(installation.clientName)}</span><span class="installation-status ${installation.isInstalled ? 'installed' : ''}">${status}${size}</span></li>`;
    }).join('');
    container.innerHTML = `<section class="game-detail-hero"${heroStyle}><div class="game-detail-hero-shade"></div><div class="game-detail-hero-content"><div class="game-detail-cover">${gameCover(g)}</div><div class="game-detail-heading"><div class="game-detail-kickers">${g.favorite ? '<span class="detail-state">★ Favourite</span>' : ''}${g.hidden ? '<span class="detail-state">Hidden</span>' : ''}${g.completionStatus ? `<span class="detail-state">${esc(g.completionStatus)}</span>` : ''}</div><h2>${esc(g.name)}</h2><div class="game-detail-links">${uniqueLinks.map(gameLinkIcon).join('')}</div></div></div></section><div class="game-detail-content">
        <section class="game-detail-summary"><div><span>Playtime</span><strong>${formatHours(g.playtime)}</strong></div><div><span>Sessions</span><strong>${g.playCount || '—'}</strong></div><div><span>Last played</span><strong>${timeAgo(g.lastActivity)}</strong></div><div><span>Community</span><strong>${score(g.communityScore)}</strong></div><div><span>Critic</span><strong>${score(g.criticScore)}</strong></div></section>
        ${(g.genres || []).length || (g.tags || []).length ? `<section class="game-detail-section"><h3>Genres & tags</h3><div class="detail-chips">${(g.genres || []).map(value => detailFilterChip('genre', value)).join('')}${(g.tags || []).map(value => detailFilterChip('tag', value)).join('')}</div></section>` : ''}
        ${hltb ? `<section class="game-detail-section"><h3>HowLongToBeat</h3><div class="hltb-detail"><div><span>Main story</span><strong>${formatHours(hltb.mainStory)}</strong></div><div><span>Main + extras</span><strong>${formatHours(hltb.mainExtra)}</strong></div><div><span>Completionist</span><strong>${formatHours(hltb.completionist)}</strong></div>${hltbProgress !== null ? `<div class="hltb-progress"><span>${hltbProgress}% of main story played</span><div><i style="width:${hltbProgress}%"></i></div></div>` : ''}</div></section>` : ''}
        ${metadata.length ? `<section class="game-detail-section"><h3>Metadata</h3><dl class="game-detail-fields">${metadata.map(([label, value]) => `<div><dt>${label}</dt><dd>${esc(value)}</dd></div>`).join('')}</dl></section>` : ''}
        ${installations ? `<section class="game-detail-section"><h3>Installation</h3><ul class="installation-list">${installations}</ul></section>` : ''}
        ${g.description ? `<section class="game-detail-section"><h3>Description</h3><div class="game-detail-text game-detail-rich-text">${renderRichGameText(g.description)}</div></section>` : ''}
        ${g.notes ? `<section class="game-detail-section"><h3>Notes</h3><div class="game-detail-text game-detail-rich-text">${renderRichGameText(g.notes)}</div></section>` : ''}
        ${uniqueLinks.length ? `<section class="game-detail-section"><h3>Links</h3><div class="game-detail-links">${uniqueLinks.map(gameLinkIcon).join('')}</div></section>` : ''}
    </div>`;
}

async function openGameDetail(id) {
    const request = ++detailRequest;
    showDetailPage('games');
    const detail = document.getElementById('game-detail');
    detail.textContent = 'Loading game details…';
    try {
        const g = await api(`/games/${encodeURIComponent(id)}`);
        if (request !== detailRequest) return;
        renderGameDetail(g, detail);
    } catch (e) {
        if (request === detailRequest) detail.textContent = 'Could not load game details. Please try again.';
    }
}

document.getElementById('games-scroll-container').addEventListener('click', event => {
    const item = event.target.closest('.game-open');
    if (item) openGameDetail(item.dataset.gameId);
});
document.getElementById('games-scroll-container').addEventListener('keydown', event => {
    const item = event.target.closest('.game-open');
    if (item && (event.key === 'Enter' || event.key === ' ')) { event.preventDefault(); openGameDetail(item.dataset.gameId); }
});
document.getElementById('game-detail-back').addEventListener('click', () => {
    detailRequest++;
    document.getElementById('page-game-detail').classList.remove('active');
    document.getElementById(`page-${detailOrigin}`).classList.add('active');
});

document.getElementById('game-detail').addEventListener('click', async event => {
    const chip = event.target.closest('[data-library-filter]');
    if (!chip) return;
    const filter = chip.dataset.libraryFilter;
    const value = chip.dataset.libraryValue;
    const select = document.getElementById(`game-${filter}-filter`);
    if (!select || !value) return;
    detailRequest++;
    document.getElementById('page-game-detail').classList.remove('active');
    document.querySelectorAll('.nav-item').forEach(item => item.classList.toggle('active', item.dataset.page === 'games'));
    document.getElementById('page-games').classList.add('active');
    await loadGameFilterOptions();
    select.value = value;
    await loadGames(true);
});

const wishlistUrl = document.getElementById('wishlist-url');
const wishlistStatus = document.getElementById('wishlist-status');
const wishlistDialogStatus = document.getElementById('wishlist-dialog-status');
const wishlistPreview = document.getElementById('wishlist-preview');
const wishlistSearchResults = document.getElementById('wishlist-search-results');
const wishlistSave = document.getElementById('wishlist-save');
const wishlistSearch = document.getElementById('wishlist-search');
const wishlistHideUnreleased = document.getElementById('wishlist-hide-unreleased');
let pendingWishlistGame = null;

function applyWishlistFilters() {
    const query = wishlistSearch.value.trim().toLowerCase();
    const today = new Date().toISOString().slice(0, 10);
    document.querySelectorAll('#wishlist-games .wishlist-game').forEach(row => {
        const matchesSearch = !query || row.dataset.wishlistName.includes(query);
        const unreleased = row.dataset.releaseDate > today;
        row.hidden = !matchesSearch || (wishlistHideUnreleased.checked && unreleased);
    });
}

function renderWishlistPreview(game) {
    const target = document.getElementById('wishlist-preview-game');
    target.replaceChildren();
    const row = document.createElement('div');
    row.className = 'wishlist-preview-row';
    if (game.coverUrl) {
        const cover = document.createElement('img');
        cover.className = 'wishlist-game-cover'; cover.src = game.coverUrl; cover.alt = ''; row.append(cover);
    }
    const details = document.createElement('div');
    const title = document.createElement('strong'); title.textContent = game.name;
    const metadata = document.createElement('span'); metadata.className = 'wishlist-game-meta';
    metadata.textContent = [game.releaseDate?.slice(0, 4), ...(game.genres || []).slice(0, 3)].filter(Boolean).join(' · ');
    details.append(title, metadata); row.append(details); target.append(row);
}

function openWishlistDialog(mode) {
    document.getElementById('wishlist-import').hidden = false;
    document.getElementById('wishlist-dialog-title').textContent = mode === 'import' ? 'Import wishlist' : 'Add game';
    document.getElementById('wishlist-url-label').textContent = mode === 'import' ? 'Wishlist link' : 'IGDB or Steam game link';
    document.getElementById('wishlist-preview-button').hidden = mode === 'import';
    document.getElementById('wishlist-import-provider-row').hidden = mode !== 'import';
    wishlistPreview.hidden = true;
    wishlistDialogStatus.textContent = '';
    wishlistUrl.focus();
}
document.getElementById('wishlist-add-button').addEventListener('click', () => {
    openWishlistDialog('add');
});
document.getElementById('wishlist-import-button').addEventListener('click', () => {
    openWishlistDialog('import');
});
document.getElementById('wishlist-dialog-close').addEventListener('click', () => {
    document.getElementById('wishlist-import').hidden = true;
    wishlistPreview.hidden = true;
});
document.getElementById('wishlist-steam-import').addEventListener('click', async () => {
    const button = document.getElementById('wishlist-steam-import');
    const originalLabel = button.textContent;
    button.disabled = true;
    button.textContent = 'Importing…';
    wishlistDialogStatus.innerHTML = '<progress id="wishlist-import-progress" max="1" value="0"></progress><span id="wishlist-import-progress-label">Starting import…</span>';
    try {
        const started = await api('/wishlist/import-steam', { method: 'POST', body: JSON.stringify({ url: wishlistUrl.value.trim() }) });
        let result;
        do {
            await new Promise(resolve => setTimeout(resolve, 400));
            result = await api(`/wishlist/import-steam/${started.jobId}`);
            const progress = document.getElementById('wishlist-import-progress');
            progress.max = Math.max(result.total, 1); progress.value = result.processed;
            document.getElementById('wishlist-import-progress-label').textContent = result.total ? `Imported ${result.imported}; processing ${result.processed} of ${result.total}.` : 'Finding games…';
        } while (!result.complete);
        if (result.error) throw new Error(result.error);
        wishlistStatus.textContent = `Imported ${result.imported} games${result.skipped ? `; skipped ${result.skipped}.` : '.'}`;
        document.getElementById('wishlist-import').hidden = true;
        await loadWishlist();
    } catch (error) { wishlistDialogStatus.textContent = error.message; }
    finally {
        button.disabled = false;
        button.textContent = originalLabel;
    }
});

async function loadWishlist() {
    const list = document.getElementById('wishlist-games');
    try {
        const games = await api('/wishlist');
        document.getElementById('wishlist-price-refreshed').textContent = `Prices refreshed ${new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}`;
        list.replaceChildren();
        let count = document.getElementById('wishlist-count');
        if (!count) {
            count = document.createElement('span');
            count.id = 'wishlist-count';
            count.className = 'header-count';
            document.querySelector('#page-wishlist .page-header').append(count);
        }
        count.textContent = `${games.length} games`;
        if (!games.length) {
            const empty = document.createElement('li');
            empty.textContent = 'Your wishlist is empty.';
            list.append(empty);
        }
        for (const game of games) {
            const row = document.createElement('li');
            row.className = 'wishlist-game';
            row.draggable = true;
            row.dataset.wishlistId = game.id;
            row.dataset.wishlistName = game.name.toLowerCase();
            row.dataset.releaseDate = game.releaseDate || '';
            const setDropTarget = target => {
                list.querySelectorAll('.drop-before').forEach(item => item.classList.toggle('drop-before', item === target));
            };
            row.addEventListener('dragstart', event => {
                event.dataTransfer.effectAllowed = 'move';
                event.dataTransfer.setData('text/plain', String(game.id));
                row.classList.add('dragging');
            });
            row.addEventListener('dragend', () => { row.classList.remove('dragging'); list.querySelectorAll('.drop-before').forEach(item => item.classList.remove('drop-before')); });
            row.addEventListener('dragenter', event => {
                event.preventDefault();
                if (list.querySelector('.wishlist-game.dragging') !== row) setDropTarget(row);
            });
            row.addEventListener('dragover', event => {
                event.preventDefault();
                event.dataTransfer.dropEffect = 'move';
                if (list.querySelector('.wishlist-game.dragging') !== row) setDropTarget(row);
            });
            row.addEventListener('drop', async event => {
                event.preventDefault();
                const dragged = list.querySelector('.wishlist-game.dragging');
                if (!dragged || dragged === row) return;
                list.insertBefore(dragged, row);
                row.classList.remove('drop-before');
                try { await api('/wishlist/order', { method: 'PUT', body: JSON.stringify({ ids: [...list.children].map(item => Number(item.dataset.wishlistId)) }) }); }
                catch (error) { wishlistStatus.textContent = error.message; await loadWishlist(); }
            });
            const dragHandle = document.createElement('span');
            dragHandle.className = 'wishlist-drag-handle';
            dragHandle.title = 'Drag to reorder';
            dragHandle.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 5a2 2 0 1 1 0 4 2 2 0 0 1 0-4m10 0a2 2 0 1 1 0 4 2 2 0 0 1 0-4M7 10a2 2 0 1 1 0 4 2 2 0 0 1 0-4m10 0a2 2 0 1 1 0 4 2 2 0 0 1 0-4M7 15a2 2 0 1 1 0 4 2 2 0 0 1 0-4m10 0a2 2 0 1 1 0 4 2 2 0 0 1 0-4Z"/></svg>';
            if (game.coverUrl) {
                const cover = document.createElement('img');
                cover.className = 'wishlist-game-cover';
                cover.src = game.coverUrl;
                cover.alt = '';
                cover.loading = 'lazy';
                row.append(cover);
            } else {
                const cover = document.createElement('div');
                cover.className = 'wishlist-game-cover wishlist-game-cover-missing';
                cover.setAttribute('aria-hidden', 'true');
                row.append(cover);
            }
            const open = document.createElement('button');
            open.className = 'wishlist-game-main';
            open.addEventListener('click', () => {
                detailRequest++;
                showDetailPage('wishlist');
                renderGameDetail(game, document.getElementById('game-detail'));
            });
            const title = document.createElement('strong');
            title.textContent = game.name;
            const metadata = document.createElement('span');
            metadata.className = 'wishlist-game-meta';
            metadata.textContent = [game.releaseDate?.slice(0, 4), ...(game.genres || []).slice(0, 3)]
                .filter(Boolean).join(' · ') || 'View game details';
            open.append(title, metadata);
            const owned = document.createElement('span');
            owned.className = 'wishlist-owned-slot';
            if (game.owned) {
                owned.classList.add('wishlist-owned');
                owned.title = 'In your library';
                owned.setAttribute('aria-label', 'In your library');
                owned.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 4h16v16H4V4m2 2v12h12V6H6m2 2h8v2H8V8m0 4h8v2H8v-2Z"/></svg>';
            }
            const price = document.createElement(game.storePrices?.length ? 'div' : (game.currentPrice?.url || game.dealUrl) ? 'a' : 'span');
            price.className = 'wishlist-game-price';
            if (!game.storePrices?.length && (game.currentPrice?.url || game.dealUrl)) {
                price.href = game.currentPrice?.url || game.dealUrl;
                price.target = '_blank';
                price.rel = 'noreferrer';
            }
            if (game.currentPrice) {
                const formatted = formatWishlistPrice(game.currentPrice.amount, game.currentPrice.currency);
                price.textContent = `${formatted} at ${game.currentPrice.shop}` +
                    (game.currentPrice.cut ? ` · -${game.currentPrice.cut}%` : '');
                price.title = `Lowest price across your included stores (normally ${formatWishlistPrice(game.currentPrice.regularAmount, game.currentPrice.currency)})`;
            } else {
                price.textContent = game.dealUrl ? '' : 'No price available';
                if (game.dealUrl) {
                    price.hidden = true;
                }
            }
            if (game.storePrices?.length) {
                price.replaceChildren();
                price.classList.add('wishlist-game-prices');
                for (const offer of game.storePrices.slice(0, 3)) {
                    const store = document.createElement('a');
                    store.className = 'wishlist-store-price';
                    store.href = offer.url || game.dealUrl || '#';
                    store.target = '_blank';
                    store.rel = 'noreferrer';
                    store.title = offer.shop;
                    const iconUrl = iconForStore(offer.shop, offer.url);
                    store.innerHTML = `${renderIcon(iconUrl, 'store-icon')}<span>${formatWishlistPrice(offer.amount, offer.currency)}</span>`;
                    price.append(store);
                }
                if (game.lowestPrice) {
                    const low = document.createElement('span');
                    low.className = 'wishlist-lowest-price';
                    low.textContent = `Historic low: ${formatWishlistPrice(game.lowestPrice.amount, game.lowestPrice.currency)}`;
                    price.append(low);
                }
            }
            const remove = document.createElement('button');
            remove.className = 'btn-icon wishlist-remove';
            remove.innerHTML = '×<span class="sr-only">Remove</span>';
            remove.setAttribute('aria-label', `Remove ${game.name} from wishlist`);
            remove.addEventListener('click', async () => {
                remove.disabled = true;
                try {
                    await api(`/wishlist/${game.id}`, { method: 'DELETE' });
                    wishlistStatus.textContent = `Removed ${game.name}.`;
                    await loadWishlist();
                } catch (error) {
                    wishlistStatus.textContent = error.message;
                    remove.disabled = false;
                }
            });
            const deal = wishlistDeal(game);
            const dealIndicator = document.createElement('span');
            dealIndicator.className = 'wishlist-deal';
            if (deal) {
                const [kind, label] = deal;
                row.classList.add(`wishlist-deal-${kind}`);
                dealIndicator.classList.add(`wishlist-deal-${kind}`);
                dealIndicator.title = label;
                dealIndicator.setAttribute('aria-label', label);
                dealIndicator.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${DEAL_ICONS[kind]}</svg>`;
            }
            const itad = document.createElement('a');
            itad.className = 'wishlist-itad-link';
            itad.href = game.dealUrl || `https://isthereanydeal.com/search/?q=${encodeURIComponent(game.name)}`;
            itad.target = '_blank';
            itad.rel = 'noreferrer';
            itad.title = 'View on IsThereAnyDeal';
            itad.setAttribute('aria-label', `View ${game.name} on IsThereAnyDeal`);
            itad.innerHTML = renderIcon(SERVICE_ICON_URLS.itad, 'wishlist-itad-icon');
            row.append(dragHandle, open, owned, price, itad, dealIndicator, remove);
            list.append(row);
        }
        applyWishlistFilters();
    } catch (error) {
        wishlistStatus.textContent = `Could not load the wishlist. ${error.message}`;
    }
}

wishlistSearch.addEventListener('input', applyWishlistFilters);
wishlistHideUnreleased.addEventListener('change', applyWishlistFilters);

document.getElementById('wishlist-refresh-prices').addEventListener('click', async event => {
    const button = event.currentTarget;
    button.disabled = true;
    try { await loadWishlist(); }
    finally { button.disabled = false; }
});

function formatWishlistPrice(amount, currency) {
    try {
        return new Intl.NumberFormat(undefined, { style: 'currency', currency }).format(amount);
    } catch (_) {
        return `${amount} ${currency}`;
    }
}

wishlistUrl.addEventListener('input', () => {
    pendingWishlistGame = null;
    wishlistPreview.hidden = true;
    wishlistDialogStatus.textContent = '';
    const term = wishlistUrl.value.trim();
    if (/^https?:\/\//i.test(term) || term.length < 2) { wishlistSearchResults.hidden = true; return; }
    clearTimeout(wishlistUrl.searchTimer);
    wishlistUrl.searchTimer = setTimeout(async () => {
        try {
            const results = await api('/wishlist/search', { method: 'POST', body: JSON.stringify({ q: term }) });
            if (term !== wishlistUrl.value.trim()) return;
            wishlistSearchResults.replaceChildren();
            for (const result of results) {
                const button = document.createElement('button');
                button.type = 'button';
                button.className = 'wishlist-search-result';
                if (result.coverUrl) {
                    const cover = document.createElement('img');
                    cover.className = 'wishlist-search-cover';
                    cover.src = result.coverUrl;
                    cover.alt = '';
                    cover.loading = 'lazy';
                    button.append(cover);
                } else {
                    const cover = document.createElement('span');
                    cover.className = 'wishlist-search-cover wishlist-search-cover-missing';
                    cover.setAttribute('aria-hidden', 'true');
                    button.append(cover);
                }
                const details = document.createElement('span');
                details.className = 'wishlist-search-details';
                const title = document.createElement('strong');
                title.textContent = result.name;
                const metadata = document.createElement('span');
                metadata.className = 'wishlist-search-meta';
                metadata.textContent = [result.releaseYear, ...(result.genres || []).slice(0, 2), ...(result.platforms || []).slice(0, 1)].filter(Boolean).join(' Â· ');
                details.append(title, metadata);
                button.append(details);
                button.addEventListener('click', () => { wishlistUrl.value = result.url; wishlistSearchResults.hidden = true; document.getElementById('wishlist-import').requestSubmit(); });
                wishlistSearchResults.append(button);
            }
            wishlistSearchResults.hidden = !results.length;
        } catch (_) { wishlistSearchResults.hidden = true; }
    }, 300);
});

document.getElementById('wishlist-import').addEventListener('submit', async event => {
    event.preventDefault();
    const button = document.getElementById('wishlist-preview-button');
    if (button.disabled) return;
    const url = wishlistUrl.value.trim();
    button.disabled = true;
    wishlistPreview.hidden = true;
    pendingWishlistGame = null;
    wishlistDialogStatus.textContent = 'Looking up game…';
    try {
        const game = await api('/wishlist/preview', { method: 'POST', body: JSON.stringify({ url }) });
        if (url !== wishlistUrl.value.trim()) return;
        pendingWishlistGame = { url, expectedId: game.id };
        renderWishlistPreview(game);
        wishlistPreview.hidden = false;
        wishlistDialogStatus.textContent = '';
    } catch (error) {
        if (url === wishlistUrl.value.trim()) wishlistDialogStatus.textContent = error.message;
    } finally {
        button.disabled = false;
    }
});

wishlistSave.addEventListener('click', async () => {
    if (!pendingWishlistGame || wishlistSave.disabled) return;
    wishlistSave.disabled = true;
    wishlistUrl.disabled = true;
    const previewButton = document.getElementById('wishlist-preview-button');
    previewButton.disabled = true;
    try {
        await api('/wishlist', { method: 'POST', body: JSON.stringify(pendingWishlistGame) });
        pendingWishlistGame = null;
        wishlistPreview.hidden = true;
        wishlistUrl.value = '';
        wishlistDialogStatus.textContent = 'Saved to wishlist.';
        await loadWishlist();
    } catch (error) {
        wishlistDialogStatus.textContent = error.message;
    } finally {
        wishlistSave.disabled = false;
        wishlistUrl.disabled = false;
        previewButton.disabled = false;
    }
});

function gamesQuery(limit, offset) {
    const params = new URLSearchParams({
        limit, offset,
        sort: document.getElementById('game-sort').value,
    });
    params.set('descending', params.get('sort') !== 'name' ? 'true' : 'false');
    const search = document.getElementById('game-search').value;
    const source = document.getElementById('game-source-filter').value;
    const genre = document.getElementById('game-genre-filter').value;
    const tag = document.getElementById('game-tag-filter').value;
    const played = document.getElementById('game-played-filter').value;
    const hltb = document.getElementById('game-hltb-filter').value;
    if (search) params.set('q', search);
    if (source) params.set('source', source);
    if (genre) params.set('genre', genre);
    if (tag) params.set('tag', tag);
    if (played) params.set('played', played);
    if (hltb) params.set('hltb', hltb);
    params.set('include_hidden', document.getElementById('game-show-hidden').checked ? 'true' : 'false');
    return params;
}

function addFilterOptions(selectId, values) {
    const select = document.getElementById(selectId);
    values.forEach(value => {
        const option = document.createElement('option');
        option.value = value;
        option.textContent = value;
        select.appendChild(option);
    });
}

async function loadGameFilterOptions() {
    if (gameFilterOptionsLoading || document.getElementById('game-source-filter').dataset.loaded) return;
    gameFilterOptionsLoading = true;
    try {
        const options = await api('/games/filters');
        addFilterOptions('game-source-filter', options.sources);
        addFilterOptions('game-genre-filter', options.genres);
        addFilterOptions('game-tag-filter', options.tags);
        document.getElementById('game-source-filter').dataset.loaded = '1';
    } catch (e) {
        console.error('Game filter options load failed:', e);
    } finally {
        gameFilterOptionsLoading = false;
    }
}

function setGamesView(view) {
    gamesView = view === 'list' ? 'list' : 'covers';
    localStorage.setItem('playnite-library-view', gamesView);
    document.getElementById('games-grid').hidden = gamesView !== 'covers';
    document.getElementById('games-list-view').hidden = gamesView !== 'list';
    document.getElementById('games-view-covers').classList.toggle('active', gamesView === 'covers');
    document.getElementById('games-view-list').classList.toggle('active', gamesView === 'list');
    document.getElementById('games-view-covers').setAttribute('aria-pressed', gamesView === 'covers');
    document.getElementById('games-view-list').setAttribute('aria-pressed', gamesView === 'list');
    document.getElementById('cover-size-control').hidden = gamesView !== 'covers';
    loadGames(true);
}

function loadSavedViews() {
    try {
        const saved = JSON.parse(localStorage.getItem(savedViewsStorageKey) || '[]');
        return Array.isArray(saved) ? saved.filter(view => view && typeof view.name === 'string' && view.state) : [];
    } catch (_) {
        return [];
    }
}

function saveSavedViews(views) {
    localStorage.setItem(savedViewsStorageKey, JSON.stringify(views));
}

function currentLibraryViewState() {
    return {
        search: document.getElementById('game-search').value,
        source: document.getElementById('game-source-filter').value,
        genre: document.getElementById('game-genre-filter').value,
        tag: document.getElementById('game-tag-filter').value,
        played: document.getElementById('game-played-filter').value,
        hltb: document.getElementById('game-hltb-filter').value,
        showHidden: document.getElementById('game-show-hidden').checked,
        sort: document.getElementById('game-sort').value,
        display: gamesView,
        coverSize: getCoverSize(),
    };
}

function renderSavedViews(selectedName = '') {
    const select = document.getElementById('game-saved-view');
    select.innerHTML = '';
    const placeholder = new Option('Saved views', '');
    select.add(placeholder);
    loadSavedViews().forEach(view => select.add(new Option(view.name, view.name)));
    select.value = selectedName;
    document.getElementById('games-delete-view').disabled = !select.value;
}

function saveCurrentLibraryView() {
    const name = window.prompt('Name this library view:')?.trim();
    if (!name) return;
    const views = loadSavedViews();
    const existing = views.findIndex(view => view.name.toLocaleLowerCase() === name.toLocaleLowerCase());
    if (existing >= 0 && !window.confirm(`Replace the saved view “${views[existing].name}”?`)) return;
    const view = { name: name.slice(0, 80), state: currentLibraryViewState() };
    if (existing >= 0) views[existing] = view;
    else views.push(view);
    saveSavedViews(views);
    renderSavedViews(view.name);
    toast(`Saved view: ${view.name}`);
}

async function applySavedLibraryView() {
    const select = document.getElementById('game-saved-view');
    const view = loadSavedViews().find(item => item.name === select.value);
    document.getElementById('games-delete-view').disabled = !view;
    if (!view) return;
    await loadGameFilterOptions();
    const state = view.state;
    document.getElementById('game-search').value = state.search || '';
    document.getElementById('game-source-filter').value = state.source || '';
    document.getElementById('game-genre-filter').value = state.genre || '';
    document.getElementById('game-tag-filter').value = state.tag || '';
    document.getElementById('game-played-filter').value = state.played || '';
    document.getElementById('game-hltb-filter').value = state.hltb || '';
    document.getElementById('game-show-hidden').checked = !!state.showHidden;
    document.getElementById('game-sort').value = state.sort || 'name';
    setCoverSize(state.coverSize || coverSizeDefault);
    setGamesView(state.display);
}

function deleteSavedLibraryView() {
    const select = document.getElementById('game-saved-view');
    const views = loadSavedViews();
    const view = views.find(item => item.name === select.value);
    if (!view || !window.confirm(`Delete the saved view “${view.name}”?`)) return;
    saveSavedViews(views.filter(item => item !== view));
    renderSavedViews();
    toast(`Deleted view: ${view.name}`);
}

function csvCell(value) {
    return `"${String(value ?? '').replaceAll('"', '""')}"`;
}

function csvGameRow(g) {
    return [
        g.name, g.source, (g.playtime || 0) / 3600, g.lastActivity,
        g.completionStatus, g.favorite, g.hidden, (g.genres || []).join('; '),
        (g.categories || []).join('; '), (g.tags || []).join('; '),
        (g.developers || []).join('; '), (g.publishers || []).join('; '),
        (g.platforms || []).join('; '), g.releaseDate,
    ].map(csvCell).join(',');
}

async function downloadGamesCsv() {
    const button = document.getElementById('games-download-csv');
    button.disabled = true;
    button.textContent = 'Preparing…';
    try {
        const allGames = [];
        let offset = 0;
        let total = 0;
        do {
            const data = await api(`/games?${gamesQuery(5000, offset)}`);
            total = data.total;
            allGames.push(...data.games);
            offset += data.games.length;
        } while (offset < total);

        const header = ['Name', 'Source', 'Playtime hours', 'Last played', 'Status', 'Favorite', 'Hidden', 'Genres', 'Categories', 'Tags', 'Developers', 'Publishers', 'Platforms', 'Release date'];
        const csv = [header.map(csvCell).join(','), ...allGames.map(csvGameRow)].join('\r\n');
        const url = URL.createObjectURL(new Blob([`\uFEFF${csv}`], { type: 'text/csv;charset=utf-8' }));
        const link = document.createElement('a');
        link.href = url;
        link.download = `playnite-library-${new Date().toISOString().slice(0, 10)}.csv`;
        link.click();
        URL.revokeObjectURL(url);
    } catch (e) {
        console.error('CSV export failed:', e);
        toast(`CSV export failed: ${e.message}`);
    } finally {
        button.disabled = false;
        button.textContent = 'Download CSV';
    }
}

async function pickRandomGame() {
    const button = document.getElementById('games-pick-random');
    button.disabled = true;
    button.textContent = 'Picking…';
    try {
        const firstPage = await api(`/games?${gamesQuery(1, 0)}`);
        if (!firstPage.total) {
            toast('No games match the current filters.');
            return;
        }
        const offset = Math.floor(Math.random() * firstPage.total);
        const result = offset === 0 ? firstPage : await api(`/games?${gamesQuery(1, offset)}`);
        const game = result.games[0];
        if (!game) throw new Error('The selected game could not be loaded');
        openGameDetail(game.id);
    } catch (e) {
        console.error('Random game pick failed:', e);
        toast(`Could not pick a game: ${e.message}`);
    } finally {
        button.disabled = false;
        button.textContent = 'Pick something';
    }
}

async function loadGames(reset = true) {
    if (reset) {
        gamesOffset = 0;
        gamesAllLoaded = false;
        document.getElementById('games-grid').innerHTML = '';
        document.getElementById('games-table').innerHTML = '';
    }
    if (gamesLoading || gamesAllLoaded) return;
    gamesLoading = true;
    document.getElementById('games-loading').style.display = 'flex';

    try {
        const data = await api(`/games?${gamesQuery(gamesLimit, gamesOffset)}`);
        gamesTotalCount = data.total;
        document.getElementById('games-count').textContent = data.total.toLocaleString();
        document.getElementById('games-info').innerHTML = `<span>${data.total.toLocaleString()} games</span>`;

        const target = gamesView === 'covers' ? 'games-grid' : 'games-table';
        const render = gamesView === 'covers' ? gameCard : gameListRow;
        document.getElementById(target).insertAdjacentHTML('beforeend', data.games.map(render).join(''));

        gamesOffset += data.games.length;
        if (gamesOffset >= data.total || data.games.length < gamesLimit) gamesAllLoaded = true;

        loadGameFilterOptions();
    } catch (e) {
        console.error('Games load failed:', e);
    } finally {
        gamesLoading = false;
        document.getElementById('games-loading').style.display = 'none';
        loadMoreGamesIfViewportHasSpace();
    }
}

function loadMoreGamesIfViewportHasSpace() {
    const container = document.getElementById('games-scroll-container');
    if (container.clientHeight === 0) return;
    if (!gamesAllLoaded && !gamesLoading && container.scrollHeight <= container.clientHeight + 100) {
        requestAnimationFrame(() => loadGames(false));
    }
}

// Infinite scroll
document.getElementById('games-scroll-container')?.addEventListener('scroll', (e) => {
    const el = e.target;
    if (el.scrollTop + el.clientHeight >= el.scrollHeight - 100) {
        loadGames(false);
    }
});

window.addEventListener('resize', loadMoreGamesIfViewportHasSpace);

// Debounced search
let searchTimer;
document.getElementById('game-search')?.addEventListener('input', () => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => loadGames(true), 250);
});
document.getElementById('game-source-filter')?.addEventListener('change', () => loadGames(true));
document.getElementById('game-genre-filter')?.addEventListener('change', () => loadGames(true));
document.getElementById('game-tag-filter')?.addEventListener('change', () => loadGames(true));
document.getElementById('game-played-filter')?.addEventListener('change', () => loadGames(true));
document.getElementById('game-hltb-filter')?.addEventListener('change', () => loadGames(true));
document.getElementById('game-show-hidden')?.addEventListener('change', () => loadGames(true));
document.getElementById('game-sort')?.addEventListener('change', () => loadGames(true));
document.getElementById('cover-size')?.addEventListener('input', (event) => setCoverSize(event.target.value));
document.getElementById('games-view-covers')?.addEventListener('click', () => setGamesView('covers'));
document.getElementById('games-view-list')?.addEventListener('click', () => setGamesView('list'));
document.getElementById('games-download-csv')?.addEventListener('click', downloadGamesCsv);
document.getElementById('games-pick-random')?.addEventListener('click', pickRandomGame);
document.getElementById('game-saved-view')?.addEventListener('change', applySavedLibraryView);
document.getElementById('games-save-view')?.addEventListener('click', saveCurrentLibraryView);
document.getElementById('games-delete-view')?.addEventListener('click', deleteSavedLibraryView);
setCoverSize(getCoverSize(), false);
renderSavedViews();
setGamesView(gamesView);

// ═══ Sync Log ═══

async function loadSyncLog() {
    try {
        const entries = await api('/dashboard/sync-log');
        const tbody = document.getElementById('sync-log-table');
        const empty = document.getElementById('synclog-empty');

        if (entries.length === 0) {
            tbody.innerHTML = '';
            empty.style.display = 'flex';
        } else {
            empty.style.display = 'none';
            tbody.innerHTML = entries.map(s => `
                <tr>
                    <td style="font-weight:500">${esc(s.clientName)}</td>
                    <td style="font-family:var(--font-mono);font-size:11px">${s.entityType}</td>
                    <td>${dirBadge(s.direction)}</td>
                    <td style="font-family:var(--font-mono);font-size:11px">${s.recordCount ?? '—'}</td>
                    <td>${statusBadge(s.status)}</td>
                    <td style="color:var(--text-dim)">${timeAgo(s.startedAt)}</td>
                    <td style="font-size:11px;color:var(--red)">${s.errorMessage ? esc(s.errorMessage) : '<span style="color:var(--text-muted)">—</span>'}</td>
                </tr>
            `).join('');
        }
    } catch (e) {
        console.error('Sync log load failed:', e);
    }
}

// ═══ Settings ═══

async function loadSettings() {
    try {
        const data = await api('/config/regcode');
        document.getElementById('setting-regcode').textContent = data.code;
    } catch (e) {
        document.getElementById('setting-regcode').textContent = '—';
    }
    const group = document.getElementById('wishlist-pricing-settings');
    try {
        const settings = await api('/wishlist/settings');
        group.hidden = false;
        document.getElementById('wishlist-shops-button').disabled = !settings.shops.length;
        document.getElementById('wishlist-pricing-description').textContent =
            settings.enabled
                ? `Lowest prices from IsThereAnyDeal in ${settings.country}. Select stores to filter; their order sets price priority. Leave every store unchecked to include all stores.`
                : `Set store filters and priority now. Add an IsThereAnyDeal API key to enable live prices.`;
        const shops = document.getElementById('wishlist-shops');
        shops.replaceChildren();
        const selected = new Set(settings.allowedShopIds);
        const priority = new Map(settings.allowedShopIds.map((id, index) => [id, index]));
        const orderedShops = [...settings.shops].sort((left, right) => {
            const leftPriority = priority.get(left.id) ?? Number.MAX_SAFE_INTEGER;
            const rightPriority = priority.get(right.id) ?? Number.MAX_SAFE_INTEGER;
            return leftPriority - rightPriority;
        });
        const saveShopOrder = async () => {
            const allowedShopIds = [...shops.querySelectorAll('input:checked')].map(item => Number(item.value));
            await api('/wishlist/settings', { method: 'PUT', body: JSON.stringify({ allowedShopIds }) });
        };
        for (const shop of orderedShops) {
            const label = document.createElement('label');
            label.className = 'wishlist-shop-option';
            const input = document.createElement('input');
            input.type = 'checkbox';
            input.value = shop.id;
            input.checked = selected.has(shop.id);
            input.addEventListener('change', async () => {
                input.disabled = true;
                try {
                    await saveShopOrder();
                    await loadSettings();
                    document.getElementById('wishlist-shops').hidden = false;
                    toast('Wishlist store filter saved');
                } catch (error) {
                    input.checked = !input.checked;
                    toast(error.message);
                } finally {
                    input.disabled = false;
                }
            });
            label.append(input, document.createTextNode(shop.title));
            if (input.checked) {
                const controls = document.createElement('span');
                controls.className = 'wishlist-shop-priority';
                for (const [direction, glyph, title] of [['up', '↑', 'Increase priority'], ['down', '↓', 'Decrease priority']]) {
                    const button = document.createElement('button');
                    button.type = 'button'; button.className = 'btn-icon'; button.textContent = glyph; button.title = title;
                    button.addEventListener('click', async () => {
                        if (direction === 'up' && label.previousElementSibling) shops.insertBefore(label, label.previousElementSibling);
                        if (direction === 'down' && label.nextElementSibling) shops.insertBefore(label.nextElementSibling, label);
                        try { await saveShopOrder(); toast('Wishlist store priority saved'); }
                        catch (error) { toast(error.message); await loadSettings(); }
                    });
                    controls.append(button);
                }
                label.append(controls);
            }
            shops.append(label);
        }
        document.getElementById('wishlist-shops-button').onclick = () => {
            shops.hidden = !shops.hidden;
        };
    } catch (e) {
        group.hidden = false;
        document.getElementById('wishlist-pricing-description').textContent = `Could not load stores: ${e.message}`;
        document.getElementById('wishlist-shops-button').disabled = true;
    }
}

function copyRegCode() {
    const code = document.getElementById('setting-regcode').textContent;
    if (code && code !== '—' && code !== 'loading...') {
        navigator.clipboard.writeText(code);
        toast('Registration code copied');
    }
}

// ═══ Auto-refresh ═══

let refreshInterval;

function startAutoRefresh() {
    refreshInterval = setInterval(() => {
        const activePage = document.querySelector('.nav-item.active')?.dataset.page;
        if (activePage === 'overview') loadOverview();
    }, 5000); // 5s
}

// ═══ Init ═══

loadOverview();
startAutoRefresh();
