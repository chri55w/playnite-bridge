# Deploying the sync server with Docker

The Docker image runs the Playnite Bridge sync server and its web dashboard on a
Linux Docker host. Install the Playnite Bridge plugin separately on each Windows
PC running Playnite.

## Before you start

You need Docker Engine, the Docker Compose plugin, Git, and a Linux host with
space for the game database and artwork. The host must be reachable from your
Playnite PCs through a network you trust.

The dashboard can manage client connections without a dashboard login. Keep it
on a trusted network; do not expose it directly to the internet. The supplied
Compose file binds the port to loopback by default. If other machines need
access, configure an appropriate private interface, VPN or authenticated
reverse proxy and firewall for your setup.

Clone the repository and enter the deployment directory:

```bash
git clone https://github.com/chri55w/playnite-bridge.git
cd playnite-bridge/deploy/docker
```

Create the persistent data directory. The container runs as UID and GID 10001:

```bash
sudo install -d -o 10001 -g 10001 -m 0700 data
```

The supplied `config.toml` stores the SQLite database under `/data` and listens
on port 19822 inside the container. Compose mounts it read-only. The database,
client credentials and artwork persist in `./data` across container updates.

## Option 1: Use a release image

When a release image is available, use the full image name and tag supplied in
its release notes. No registry image is configured by default in this
repository. Set `PLAYNITE_IMAGE` to that name; the example below is a placeholder,
not a published image address:

```bash
export PLAYNITE_IMAGE=registry.example.com/owner/playnite-bridge:1.5.3.4
docker compose pull
docker compose up -d --no-build --wait
```

Keep `PLAYNITE_IMAGE` set when running later Compose commands, or set it in a
local `.env` file in this directory. Use the image name from the release rather
than assuming a registry address.

## Option 2: Build from source

Check out the commit or release you want to run, then build and start it:

```bash
docker compose build
docker compose up -d --wait
```

The default local image name is `playnite-bridge:1.5.3.4`. The build runs the
sync server's Rust tests before building the release binary. Docker needs
network access to obtain the base images and dependencies on an initial build.

## Check the server and connect Playnite

On the Docker host:

```bash
docker compose ps
curl --fail http://127.0.0.1:19822/api/dashboard/overview
docker compose logs --tail=100
```

Open `http://127.0.0.1:19822` in a browser on the Docker host, or use your
configured private address or reverse proxy from another machine. In Playnite,
open **Settings > Plugins > Playnite Bridge > Sync**, connect to the server and
approve the connection using the registration code or dashboard.

To bind to a specific private host interface, set `PLAYNITE_BIND_IP` in your
environment or local `.env` file before starting Compose. `PLAYNITE_PORT`
changes the host port. These change the host-side mapping; the server continues
to listen on port 19822 inside the container.

## Optional: Wishlist and prices

To search IGDB and add games to the wishlist, add a `[wishlist]` section to
`config.toml` with your [IGDB Twitch app credentials](https://api-docs.igdb.com/#account-creation).
An [IsThereAnyDeal API key](https://isthereanydeal.com/apps/) is optional and
enables price information:

```toml
[wishlist]
igdb_client_id = "your-client-id"
igdb_client_secret = "your-client-secret"
itad_api_key = "your-isthereanydeal-api-key"
itad_country = "GB" # Optional; defaults to US
```

Keep the populated config private and do not commit credentials. Restart the
container after changing it:

```bash
docker compose restart
```

## Updating

Back up the data first. For a release image, set `PLAYNITE_IMAGE` to the new
release tag, then run `docker compose pull` and
`docker compose up -d --no-build --wait`. For a source build, update your
checkout to the intended revision, run `docker compose build`, then
`docker compose up -d --wait`.

For the sync check-in changes in version 1.5.3.4, update the server before
installing the updated Playnite plugin on each PC. Older plugins do not send
the new completion check-in, so their last-sync timestamps will not advance
until they are updated.

## Backups

The included backup tool creates and verifies stopped-service backups. It
includes the database, artwork and deployment files, which can contain secrets;
store backups securely. See its commands and options with:

```bash
python3 scripts/backup.py --help
python3 scripts/backup.py backup --help
python3 scripts/backup.py restore --help
```

## Development validation

`docker-compose.validation.yml` is a separate disposable project that uses a
separate data directory and port 29822. It creates synthetic data: never point
it at a real library. Its build currently uses the same local image tag as the
production Compose file, so it can replace that local tag. Use it only when
you understand the effect on your local images.

The offline source checks can be run from this directory with
`python3 tests/source_checks.py`. `docker compose config --quiet` additionally
checks the Compose configuration and requires Docker Compose.
