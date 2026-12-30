# Starboard installation and PostgreSQL migration

## After initial setup

For subsequent updates, run the commands below. The bot applies any pending SQLx migrations at startup. Preserve the deployment .env, Compose file, Caddyfile, and volumes.

```bash
git -C app pull --ff-only
podman compose build bot starboard-web
podman compose up -d --force-recreate --no-deps bot starboard-web
podman compose logs --tail=80 bot starboard-web
```

The bot embeds the page and `starboard-web` serves the board URLs. Recreate both after a routing update. If the bot was already recreated and board URLs return 404, run `podman compose up -d --force-recreate --no-deps starboard-web`.

## Upgrade an existing deployment

Keep the existing deployment directory, Compose project name, database volume, and bot settings. The Starboard name applies to the website and the Purdue Hackers ID application. Select the existing Discord board by its configured `WEB_STARBOARD_ID`.

For host-managed Caddy, follow this upgrade section. The Caddy administrator handles configuration validation and reload using the host installation. The fresh-install commands for the Compose `web` service only apply when Caddy runs in that Compose project.

1. In the [Purdue Hackers ID dashboard](https://id.purduehackers.com/), create a sign-in application named **Starboard**. Select `openid` and enter the exact **Redirect URL**, such as `https://starboard.example.com/callback`, using the real public HTTPS hostname. Copy the client ID. If you enable a confidential client, also copy the generated client secret.
2. Add these entries to the private `.env` next to the production Compose file. Generate `STARBOARD_SESSION_SECRET` once with `openssl rand -hex 32` and paste the output. Remove the `PH_ID_CLIENT_SECRET` line for a public client. Use the hostname alone for `DOMAIN`.

   ```dotenv
   DOMAIN=starboard.example.com
   PH_ID_CLIENT_ID=your-registered-client-id
   PH_ID_CLIENT_SECRET=your-confidential-client-secret
   STARBOARD_SESSION_SECRET=your-generated-64-character-hex-value
   ```

3. For host-managed Caddy, add this entry under `services:` in the existing Compose file. These paths assume the checkout is in `app/` and the bot already writes to the deployment's `www/`. With containerized Caddy on the same Compose network, use the service and Caddy configuration in [step 3](#3-configure-the-server).

   ```yaml
   starboard-web:
     build:
       context: ./app/web
       dockerfile: Containerfile
     restart: unless-stopped
     environment:
       STARBOARD_ORIGIN: https://${DOMAIN:?missing domain}
       PH_ID_CLIENT_ID: ${PH_ID_CLIENT_ID:?missing Purdue Hackers ID client ID}
       PH_ID_CLIENT_SECRET: ${PH_ID_CLIENT_SECRET:-}
       STARBOARD_SESSION_SECRET: ${STARBOARD_SESSION_SECRET:?missing session secret}
     volumes:
       - ./www:/srv:ro
     ports:
       - "127.0.0.1:8080:8080"
   ```

4. From the existing deployment directory, with the updated checkout in `app/`, build and start both services. On Docker use `sudo docker compose` in place of `podman compose`.

   ```sh
   podman compose build bot starboard-web
   podman compose up -d --force-recreate --no-deps bot starboard-web
   podman compose logs --tail=50 bot starboard-web
   ```

5. Check read access from the web container with `podman compose exec starboard-web sh -c 'test -r /srv/index.html && test -r /srv/feed.json'`. If the files exist on the host but the read check fails under rootless Podman, see [export access under rootless Podman](#export-access-under-rootless-podman). For host-managed Caddy, check that `curl -sSI http://127.0.0.1:8080/feed.json` returns HTTP 401. Both checks must pass. The anonymous request is rejected before the service reads the file.
6. Hand off the proxy change to the Caddy administrator, then run the public checks in [step 8](#8-serve-the-site-over-https).

### Export access under rootless Podman

From the deployment directory, check whether both export files exist with `ls -ld ./www ./www/index.html ./www/feed.json`. If either file is missing, check the bot logs and its `/www` bind mount. If both exist but are unreadable in the web container, map the deployment user's host identity to the Node image's user by adding `userns_mode: "keep-id:uid=1000,gid=1000"` to the `starboard-web` service. Where the bot already uses `group_add: [keep-groups]` for access via a host group, add that setting to the web service using the same runtime. Keep the `./www:/srv:ro` mount. Recreate only the web service with `podman compose up -d --no-deps --force-recreate starboard-web` and rerun both checks. [Podman user namespaces and groups](https://docs.podman.io/en/stable/markdown/podman-run.1.html)

### Caddy handoff for the sysadmin

In the existing HTTPS site block for the Starboard hostname, replace the static file handlers for the Starboard export with the following directive. It routes the home page, login, callback, logout, and feed through the same web service. Keep TLS on the public hostname and remove any other public route or hostname that serves the export directory directly.

```caddyfile
reverse_proxy 127.0.0.1:8080
```

If the host port is already taken, change the host side of the Compose mapping and the Caddy upstream to the same available port. The container still listens on port 8080. Validate and reload the active Caddy configuration using the host's existing service procedure.

## Fresh installation

This procedure assumes a fresh Ubuntu 24.04 x86-64 VPS, a sudo-capable SSH user, and Docker Engine with rootful Compose. Run the commands in Bash. Stop on any error. If you already operate a web server, use the existing-server option in step 8.

**Keep the local bot online through step 4.** Stop it before taking the final dump. Keep the local database intact. Never run two bot instances with this token during the move.

## 1. Publish the branch locally

From your development checkout, verify that the remote is your intended repository and that you have no missing commits.

```bash
git status -sb
git remote get-url origin
git log -1 --oneline
git push -u origin feature/sobboard-web
```

Only committed files travel through Git. The web branch includes the page, the exporter, and the Starboard sign-in service. Neither the Ship submodule nor Bun is needed to build the bot. Make sure you have the existing Discord bot token, numeric bot ID and manager role IDs in your secret manager before stopping the local process. Keep the same Discord application and guild. No new bot invite is needed.

On the VPS, point a DNS A record such as `starboard.example.com` to its public IP. Only add AAAA if IPv6 works. Allow SSH from your administration address and inbound TCP 80 and 443 for Caddy. Keep database ports 5432 and 5433 closed. Check the hosting provider's firewall as well. Caddy needs a reachable domain for [automatic HTTPS](https://caddyserver.com/docs/automatic-https).

## 2. Install Docker and clone on the VPS

Run on a fresh Ubuntu host. Skip the Docker installation if you already have Docker Engine with Compose v2 or newer and Buildx. For other distributions follow [Docker's installation guide](https://docs.docker.com/engine/install/).

```bash
sudo apt-get update
sudo apt-get install -y ca-certificates curl git openssl nano python3
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSL https://download.docker.com/linux/ubuntu/gpg -o /etc/apt/keyrings/docker.asc
sudo chmod a+r /etc/apt/keyrings/docker.asc
echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/ubuntu $(. /etc/os-release && echo "$VERSION_CODENAME") stable" | sudo tee /etc/apt/sources.list.d/docker.list
sudo apt-get update
sudo apt-get install -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
sudo systemctl enable --now docker
sudo docker compose version
```

Use a GitHub read-only deploy key for a private repository. If your repository is public, you can use `https://github.com/CodeMyFate/genericemojiboard.git` instead.

```bash
mkdir -p ~/starboard
cd ~/starboard
chmod 700 .
git clone --branch feature/sobboard-web git@github.com:CodeMyFate/genericemojiboard.git app
git -C app log -1 --oneline
sudo install -d -o 65532 -g 65532 -m 0755 www
```

For an existing clean clone at `~/starboard/app`, replace the clone command with `git -C app fetch origin`, `git -C app switch feature/sobboard-web`, then `git -C app pull --ff-only`. Check that the local and remote commit hashes match.

**Run all VPS Compose commands from `~/starboard`.** The supplied `app/compose.yml` is for development. The production file below builds from `app/Containerfile`, keeps secrets outside the build context, and mounts the generated site separately.

## 3. Configure the server

Generate new database passwords **once**, before initializing the database. The file creation below refuses to overwrite an existing .env. Preserve these credentials across deployments.

```bash
cd ~/starboard
(
  set -euC
  umask 077
  cat > .env <<EOF
PG_ADMIN_PASSWORD=$(openssl rand -hex 32)
APP_PASSWORD=$(openssl rand -hex 32)
STARBOARD_SESSION_SECRET=$(openssl rand -hex 32)
PH_ID_CLIENT_ID=
DISCORD_TOKEN=
BOT_ID=
STARBOARD_MANAGER_ROLE_IDS=
WEB_STARBOARD_ID=1
DOMAIN=starboard.example.com
EOF
)
nano .env
```

Enter your Discord token, bot ID, comma-separated manager role IDs, and real domain. An empty manager list blocks everyone from `/starboards`. Confirm the database board ID in step 6. If you used optional settings like `OWNER_IDS`, `ERROR_CHANNEL_ID`, `MAIN_GUILD`, Patreon or support roles, add each needed value to .env **and** the bot's environment mapping below. Do not set optional numeric values to empty strings. Production mode enables notifications.

Register the Purdue Hackers ID application and fill in `PH_ID_CLIENT_ID` in the private `.env`. Add `PH_ID_CLIENT_SECRET` for a confidential client. [Hosting with Purdue Hackers ID](README.md#hosting-with-purdue-hackers-id)

Create `~/starboard/compose.yaml` with this content.

```yaml
name: starboard
services:
  db:
    image: postgres:18
    restart: unless-stopped
    environment:
      POSTGRES_PASSWORD: ${PG_ADMIN_PASSWORD:?missing PG_ADMIN_PASSWORD}
    volumes:
      - pgdata:/var/lib/postgresql
    healthcheck:
      test: ["CMD", "pg_isready", "-h", "127.0.0.1", "-U", "postgres", "-d", "postgres"]
      interval: 5s
      timeout: 5s
      retries: 20
  bot:
    build:
      context: ./app
      dockerfile: Containerfile
    restart: unless-stopped
    depends_on:
      db:
        condition: service_healthy
    working_dir: /
    environment:
      SB_DATABASE_URL: postgres://starboard:${APP_PASSWORD:?missing APP_PASSWORD}@db:5432/starboard
      SB_MAX_DB_CONNECTIONS: "10"
      DISCORD_TOKEN: ${DISCORD_TOKEN:?missing DISCORD_TOKEN}
      BOT_ID: ${BOT_ID:?missing BOT_ID}
      STARBOARD_MANAGER_ROLE_IDS: ${STARBOARD_MANAGER_ROLE_IDS:?missing manager roles}
      PREMIUM_GUILD_IDS: ${PREMIUM_GUILD_IDS:-}
      WEB_STARBOARD_ID: ${WEB_STARBOARD_ID:-}
      WEB_STARBOARD_IDS: ${WEB_STARBOARD_IDS:-}
      WEB_ONLY: ${WEB_ONLY:-false}
      SHARDS: "1"
      DEVELOPMENT: "false"
      RUST_LOG: info
    volumes:
      - ./www:/www
  starboard-web:
    build:
      context: ./app/web
      dockerfile: Containerfile
    restart: unless-stopped
    environment:
      STARBOARD_ORIGIN: https://${DOMAIN:?missing domain}
      PH_ID_CLIENT_ID: ${PH_ID_CLIENT_ID:?missing Purdue Hackers ID client ID}
      PH_ID_CLIENT_SECRET: ${PH_ID_CLIENT_SECRET:-}
      STARBOARD_SESSION_SECRET: ${STARBOARD_SESSION_SECRET:?missing session secret}
    volumes:
      - ./www:/srv:ro
  web:
    image: caddy:2
    restart: unless-stopped
    environment:
      DOMAIN: ${DOMAIN:?missing domain}
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - certificates:/data
      - caddy_config:/config
volumes:
  pgdata:
  certificates:
  caddy_config:
```

Build the bot and sign-in service. This step applies with either Caddy setup.

```bash
sudo docker compose config --quiet
sudo docker compose pull db
sudo docker compose build bot starboard-web
```

If Caddy runs in this Compose project, create and validate its configuration. For host-managed Caddy, proceed to step 4 and use the [Caddy handoff](#caddy-handoff-for-the-sysadmin) when you reach step 8.

```bash
cat > Caddyfile <<'EOF'
{$DOMAIN} {
    reverse_proxy starboard-web:8080
}
EOF
sudo docker compose pull web
sudo docker compose run --rm --no-deps web caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
```

A Rust release build may take several minutes. Build before scheduling downtime. Avoid sharing plain `docker compose config` output because it expands credentials.

## 4. Prepare an empty PostgreSQL 18 target

Start **only** the database. The bot applies SQLx migrations at startup, which would create conflicting tables before the restore.

For Podman Compose providers without `up --wait`, run these commands from the production Compose directory as the deployment user. Wait for `pg_isready` to report `accepting connections` before listing the databases. If it keeps reporting that PostgreSQL is unavailable, inspect `podman compose logs --tail=50 db`.

```bash
podman compose up -d db
podman compose exec db pg_isready -h 127.0.0.1 -U postgres -d postgres
podman compose exec -T db psql -X -U postgres -d postgres -c '\l'
```

For Docker Compose, use its built-in readiness wait.

```bash
sudo docker compose up -d --wait db
sudo docker compose exec -T db psql -X -U postgres -d postgres -c '\l'
```

If a `starboard` database or role already exists, stop and inspect it. These next commands assume a fresh instance. They use the generated hex password, create a non-superuser application role and make that role the database owner.

```bash
(
  set -euo pipefail
  password=$(sed -n 's/^APP_PASSWORD=//p' .env)
  [[ "$password" =~ ^[0-9a-f]{64}$ ]] || exit 1
  sudo docker compose exec -T db psql -X -v ON_ERROR_STOP=1 -U postgres -d postgres <<SQL
CREATE ROLE starboard LOGIN PASSWORD '$password';
CREATE DATABASE starboard OWNER starboard TEMPLATE template0;
SQL
)
sudo docker compose exec -T db psql -X -U starboard -d starboard -c '\dt'
```

Expect no tables. Changing .env later does not reset existing PostgreSQL role passwords. Never delete the volume to fix authentication.

## 5. Freeze writes and transfer the local database

**On the local computer**, verify the source. The original bot used 127.0.0.1 port 5433, database and role `starboard`. Use your actual local credentials if they differ. Keep PostgreSQL running. If you normally export PGPASSWORD, use your existing environment, or let the tools prompt.

```bash
export PGHOST=127.0.0.1 PGPORT=5433 PGDATABASE=starboard PGUSER=starboard
psql -X -v ON_ERROR_STOP=1 -c 'SELECT current_database(), current_user, version();' \
  -c 'SELECT id, name, guild_id, channel_id, private FROM starboards;'
pg_dump --version
```

Use PostgreSQL 18 client tools for an 18 source and target. If your source is newer than 18, choose a matching or newer target and client first. See [pg_dump compatibility](https://www.postgresql.org/docs/18/app-pgdump.html).

Stop your **local bot** with Ctrl+C, or stop its service and prevent automatic restarts. Wait for it to exit. Do not stop its database. Reactions during downtime may need recounting.

```bash
umask 077
mkdir -p ~/starboard-backups
cd ~/starboard-backups
cutover=$(mktemp -d "$HOME/starboard-backups/cutover.XXXXXXXX")
cd "$cutover"
cat > check.sql <<'SQL'
SELECT 'messages', count(*) FROM messages
UNION ALL SELECT 'votes', count(*) FROM votes
UNION ALL SELECT 'members', count(*) FROM members
UNION ALL SELECT 'reposts', count(*) FROM starboard_messages
UNION ALL SELECT 'boards', count(*) FROM starboards
ORDER BY 1;
SELECT id, name, guild_id, channel_id, enabled, private, required,
       required_remove, self_vote, upvote_emojis FROM starboards ORDER BY id;
SELECT version, success FROM _sqlx_migrations ORDER BY version;
SQL
psql -X -At -v ON_ERROR_STOP=1 -f check.sql > source.txt
cat source.txt
pg_dump -Fc -f starboard.dump
pg_restore --list starboard.dump > contents.txt
sha256sum starboard.dump > starboard.sha256
scp starboard.dump starboard.sha256 check.sql source.txt YOUR_USER@YOUR_VPS:~/starboard/
```

Replace `YOUR_USER@YOUR_VPS` with the SSH destination you used above. Check each command succeeded, especially the dump. This is a full database export including sequences and SQLx migration history. Keep the archive private and retain it off the VPS.

## 6. Restore and compare before starting the bot

**On the VPS** run the following. Never restore over an active or populated database.

```bash
cd ~/starboard
chmod 600 starboard.dump starboard.sha256 source.txt check.sql
sha256sum -c starboard.sha256
```

Continue only if the checksum reports OK. The restore uses a single transaction, so a failed restore rolls back. The new application role owns the restored objects. See [pg_restore options](https://www.postgresql.org/docs/18/app-pgrestore.html).

```bash
sudo docker compose exec -T db pg_restore -U starboard -d starboard \
  --no-owner --no-privileges --exit-on-error --single-transaction < starboard.dump
sudo docker compose exec -T db psql -X -U starboard -d starboard \
  -At -v ON_ERROR_STOP=1 < check.sql > restored.txt
diff -u source.txt restored.txt
cat restored.txt
```

Expect no diff and all migrations marked `t`. If anything differs, leave both bots stopped and investigate. Confirm `WEB_STARBOARD_ID` matches the restored board you intend to publish. Fix .env now if necessary. Do not manually run `migrate.sql` or recreate the starboard.

## 7. Start the bot privately

```bash
sudo docker compose up -d bot
sudo docker compose ps
sudo docker compose logs --tail=100 -f bot
```

Look for a shard connection and `Successfully registered commands`. Ctrl+C exits the log viewer. A missing .env warning inside the container is expected because Compose injects environment variables. A missing Patreon token is fine if Patreon is unused.

Check the local output before serving it.

```bash
ls -l www
python3 -c 'import json; print(len(json.load(open("www/feed.json"))), "posts")'
```

Verify `/ping`, then use a manager account to run `/starboards view` with the configured board name. Add a matching reaction to a fresh message and meet the configured threshold using eligible users. In default mode, confirm the Discord repost and the corresponding feed update. In web-only mode, check the feed update. The exporter checks every five seconds, browsers every ten. Initial backfill may take longer. The exporter checks the latest 100 entries.

## 8. Serve the site over HTTPS

If Caddy runs in this Compose project, start both services.

```bash
sudo docker compose up -d starboard-web web
sudo docker compose logs --tail=50 starboard-web web
```

For host-managed Caddy, publish the loopback port as shown in the [upgrade steps](#upgrade-an-existing-deployment), start `starboard-web`, and apply the [Caddy handoff](#caddy-handoff-for-the-sysadmin).

Verify the public hostname.

```bash
curl -fsS https://starboard.example.com/
curl -sSI https://starboard.example.com/feed.json
```

Replace the example domain. The page should show Starboard with Purdue Hackers ID sign-in. The anonymous feed request should return HTTP 401 and `Cache-Control: private, no-store`. In a browser, sign in with a Purdue Hackers ID, confirm that the browser returns to Starboard and displays the feed, and check that `/feed.json` loads in the same browser session. Sign out and reload `/feed.json` to confirm access is denied again.

**Sign-in troubleshooting.** If Purdue Hackers ID rejects the redirect URL, compare the registered URL with the public origin and `/callback`. For an error after returning from ID, check that the client ID and secret belong to the same registration and that the browser stayed on the registered HTTPS hostname. An anonymous public feed response of HTTP 200 with JSON means the export is still reachable directly. Have the sysadmin remove that route before relying on sign-in.

## 9. Operations and rollback

- For a quick shutdown of the site, run `sudo docker compose stop starboard-web`. Stopping the bot leaves the last files on disk.
- For a failed migration before new writes, run `sudo docker compose stop web bot`, verify the VPS bot has stopped, then restart the old bot against the untouched local database. If the VPS has accepted new votes or changes, take a fresh VPS dump and reconcile or restore it into a separate local database before reverting. The original copy lacks those writes.
- If PostgreSQL fails authentication, check the role and original generated passwords. If the exporter cannot write, check the mount and directory ownership. If Discord rejects privileged intents, verify Server Members and Message Content in the original app's Developer Portal.
- Schedule backups and store encrypted copies off-host. A Docker volume alone is not a backup. Never run `docker compose down -v` on the production stack.

Take a backup before upgrades. Run from `~/starboard` on the VPS.

```bash
(
  set -eu
  umask 077
  mkdir -p backups
  file="backups/starboard-$(date -u +%Y%m%dT%H%M%SZ).dump"
  sudo docker compose exec -T db pg_dump -U starboard -Fc starboard > "$file.partial"
  sudo docker compose exec -T db pg_restore --list < "$file.partial" > /dev/null
  mv "$file.partial" "$file"
)
```
