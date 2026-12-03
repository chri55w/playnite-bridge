# Playnite Bridge

A [Playnite](https://playnite.link/) plugin with REST API, cross-PC game library sync, and Xbox button integration for handhelds.

This fork of [rollacode/Playnite Bridge](https://github.com/rollacode/playnite-bridge) focuses on distributing the sync backend and dashboard as a Docker container, and adds a number of quality-of-life features to the dashboard. The plugin is installed in Playnite on each Windows PC; the Windows tray backend is not a deployment target for this fork.

- **REST API** — 50+ endpoints for AI agents and automation
- **Sync** — playtime, categories, tags, artwork across machines via Tailscale/LAN
- **Xbox Button** — replace Xbox FSE with Playnite on ROG Ally, Legion Go, etc.

## Features

### HTTP API
- **50+ endpoints** on `localhost:19821` covering the entire Playnite SDK
- **AI Skill file** — paste into any AI chat (ChatGPT, Claude, Gemini) for full library control
- **Bearer token auth** with rotation
- **Game management** — search, create, update, delete, launch, install/uninstall
- **Library metadata** — categories, tags, genres, features, platforms, series, and more
- **Advanced query** — filters, sorting, groupBy analytics
- **View control** — select games, apply filters, get UI state
- **Auto-categorization** by genre
- **Artwork fetching** from Steam CDN and IGDB
- **Code execution** — run arbitrary C# inside Playnite via `/api/eval`
- **Plugin integration** — SuccessStory achievements, GameActivity sessions

### Game Library Sync
- **Sync across PCs** — playtime, categories, tags, genres, completion status, favorites
- **Artwork sync** — covers, icons, backgrounds via content-addressed storage (SHA-256)
- **Text metadata** — descriptions, developers, publishers, features, platforms, series
- **Reactive sync** — changes push within 5 seconds of editing a game
- **Tailscale discovery** — the plugin can scan Tailscale peers for a reachable backend
- **Connection approval** — PSR registration code or dashboard approve button
- **Conflict resolution** — MAX playtime, UNION collections, last-writer-wins for metadata
- **Canonical key dedup** — same game from different PCs merges by store ID (e.g. `steam:292030`)
- **Web dashboard** — monitor clients, browse library, manage connections

### Additions in this fork
- **Docker backend** — headless Linux server with persistent database and artwork storage, plus backup and restore tooling
- **Library dashboard** — cover and list views, cover-size control, filters, saved views, CSV export and a random game picker
- **Game details** — metadata, playtime, tags, genres and external links; game chips can filter the library
- **HowLongToBeat** — sync cached extension data for display and filtering
- **Duplicate-aware browsing** — hidden games, including DuplicateHiderNG `[DH]` entries, are excluded by default and can be shown
- **Shared wishlist** — IGDB search, IGDB/Steam links, Steam wishlist import, reordering, search, unreleased filter and owned-game indicators
- **Wishlist pricing** — optional IsThereAnyDeal offers, historic lows, deal highlights, store filters and priority
- **Sync visibility** — expanded sync log, successful no-change check-ins and reliable large-library pagination
- **Homepage integration** — [custom API widget example](deploy/homepage/services.example.yaml)

## Screenshots

### Overview
![Dashboard overview showing library statistics, connected clients and recent activity](docs/screenshots/overview.png)

### Library
![Library cover view with filters and saved views](docs/screenshots/library.png)

### Game details
![Game details showing metadata, playtime and HowLongToBeat estimates](docs/screenshots/game-details.png)

### Wishlist
![Wishlist showing game covers, store prices and deal highlights](docs/screenshots/wishlist.png)

<details>
<summary>Sync log and settings</summary>

![Sync log showing recent operations](docs/screenshots/sync-log.png)

![Dashboard settings including wishlist pricing](docs/screenshots/settings.png)

</details>

## Installation

### Sync Backend
Deploy the Docker server using the [Docker deployment guide](deploy/docker/README.md). It covers release images, source builds, persistent data, networking, configuration and updates.

### Plugin
1. Download this fork's Playnite Bridge `.pext` package from [Releases](../../releases)
2. Drag onto Playnite to install
3. Restart Playnite — API starts on port **19821**

### Connecting
1. In Playnite: **Settings > Plugins > Playnite Bridge > Sync**
2. Click **Scan for Backends**, or enter the Docker server's address manually if it is not found
3. Click **Connect**, then enter the PSR registration code shown in dashboard Settings or approve from the dashboard
4. Sync starts automatically

## Sync Settings

Per-client settings in the plugin:
- **Sync interval** — 1 / 5 / 15 / 30 minutes / Off
- **Sync on game changes** — reactive sync when you edit status, categories, tags
- **Sync artwork** — covers, icons, backgrounds

Sync checks pause while Playnite reports a game running. Successful no-change checks update client timestamps without adding empty sync-log entries.

### What Syncs

| Data | Strategy |
|------|----------|
| Playtime | MAX across machines |
| Categories, tags, genres, features | Merged from all |
| Completion status, favorite, hidden | Last edit wins |
| Description, developers, publishers | Fills empty fields |
| Covers, icons, backgrounds | Content-addressed (SHA-256 hash diff) |
| Custom statuses (e.g. "Don't Care") | Auto-created if missing |
| Installation status | Per-machine (not synced) |

Games are matched by store ID (e.g. Steam AppID). Games without a source are not synced.

Deleting the last local copy of a synced game removes it from the shared library and other updated clients on their next sync. Offline removals survive a restart. Adding the game to Playnite again records a new addition.

## AI Integration

### Quick Start
1. **Main Menu > Playnite Bridge > Copy AI Skill to Clipboard**
2. Paste into any AI chat
3. Done — the AI can manage your library

### Settings
**Settings > Plugins > Playnite Bridge** — API status, token, AI skill, MCP config for Claude Desktop, ChatGPT URL.

## API Overview

The plugin API uses `Authorization: Bearer <token>`. Full docs in [`docs/api.md`](docs/api.md) and [`skill.md`](skill.md).

| Category | Endpoints | Examples |
|----------|-----------|---------|
| Games | 20 | Search, CRUD, launch, install, categories, tags, cover art |
| Query | 1 | Advanced filters, sort, groupBy analytics |
| Collections | 18 | Categories, genres, tags, features, platforms, sources |
| Plugin Data | 3 | Achievements, activity, plugins |
| View | 4 | UI state, selection, filters |
| App | 4 | Version, addons, stats, notifications |
| Automation | 2 | Auto-categorize, batch artwork fetch |
| Auth | 2 | Token rotation, skill generation |
| Eval | 1 | Execute C# code inside Playnite |

## Sync Backend

The Rust server runs headlessly in Docker:
- **SQLite** database (WAL mode)
- **Web dashboard** with infinite scroll library browser
- **Content-addressed image storage** on disk
- **Docker Compose** deployment with persistent data

To enable wishlist search and imports, configure IGDB credentials on the server. An IsThereAnyDeal API key is optional and enables pricing. See [wishlist configuration](deploy/docker/README.md#optional-wishlist-and-prices) in the Docker guide.

## Building from Source

### Plugin
```bash
cd src && dotnet build -c Release
```

### Sync Backend
See the [Docker deployment guide](deploy/docker/README.md#option-2-build-from-source) for building the server image.

### Tests
```bash
cd tests && dotnet test
cd sync-backend && cargo test --no-default-features
```

## Xbox Button / Handheld (FSE)

Replace the Xbox Full Screen Experience with Playnite on handhelds (ROG Ally, Legion Go, etc.):

1. In Playnite: **Settings > Plugins > Playnite Bridge > Xbox Button (FSE)**
2. Click **Install** (requires admin for certificate)
3. Go to **Windows Settings > Gaming > Full Screen Experience**
4. Select **Playnite** from the dropdown

Now the Xbox/Legion/ROG button opens Playnite in fullscreen. To remove: click Uninstall in plugin settings, or right-click "Playnite" in Start Menu > Uninstall.

## Security

- Plugin API on port 19821, protected by Bearer token; keep it private, especially because `/api/eval` executes C#
- Sync backend on port 19822; client registration requires approval
- The dashboard can manage clients without a dashboard login: keep it on a trusted network, behind a VPN or suitable authenticated access
- Tailscale provides encrypted transport for cross-network sync when configured
- Token auto-generated, rotatable, stored locally
- Images addressed by SHA-256 hash

## License

[MIT](LICENSE). Based on the original work by [rollacode](https://github.com/rollacode/playnite-bridge).
