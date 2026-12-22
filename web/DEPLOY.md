# Sobboard installation and PostgreSQL migration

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

Only committed files travel through Git. The web branch includes the static page and the exporter. Neither the Ship submodule nor Bun is needed to build the bot. Make sure you have the existing Discord bot token, numeric bot ID and manager role IDs in your secret manager before stopping the local process. Keep the same Discord application and guild. No new bot invite is needed.

On the VPS, point a DNS A record such as `sob.example.com` to its public IP. Only add AAAA if IPv6 works. Allow SSH from your administration address and inbound TCP 80 and 443 for Caddy. Keep database ports 5432 and 5433 closed. Check the hosting provider's firewall as well. Caddy needs a reachable domain for [automatic HTTPS](https://caddyserver.com/docs/automatic-https).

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
mkdir -p ~/sobboard
cd ~/sobboard
chmod 700 .
git clone --branch feature/sobboard-web git@github.com:CodeMyFate/genericemojiboard.git app
git -C app log -1 --oneline
sudo install -d -o 65532 -g 65532 -m 0755 www
```

For an existing clean clone at `~/sobboard/app`, replace the clone command with `git -C app fetch origin`, `git -C app switch feature/sobboard-web`, then `git -C app pull --ff-only`. Check that the local and remote commit hashes match.

**Run all VPS Compose commands from `~/sobboard`.** The supplied `app/compose.yml` is for development. The production file below builds from `app/Containerfile`, keeps secrets outside the build context, and mounts the generated site separately.

## 3. Configure the server

Generate new database passwords **once**, before initializing the database. The file creation below refuses to overwrite an existing .env. Preserve these credentials across deployments.

```bash
cd ~/sobboard
(
  set -euC
  umask 077
  cat > .env <<EOF
PG_ADMIN_PASSWORD=$(openssl rand -hex 32)
APP_PASSWORD=$(openssl rand -hex 32)
DISCORD_TOKEN=
BOT_ID=
STARBOARD_MANAGER_ROLE_IDS=
WEB_STARBOARD_ID=1
DOMAIN=sob.example.com
EOF
)
nano .env
```

Enter your Discord token, bot ID, comma-separated manager role IDs, and real domain. An empty manager list blocks everyone from `/starboards`. Confirm the database board ID in step 6. ID 1 was Sobboard in the original database. If you used optional settings like `OWNER_IDS`, `ERROR_CHANNEL_ID`, `MAIN_GUILD`, Patreon or support roles, add each needed value to .env **and** the bot's environment mapping below. Do not set optional numeric values to empty strings. Production mode enables notifications.

Create `~/sobboard/compose.yaml` with this content.

```yaml
name: sobboard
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
      WEB_STARBOARD_ID: ${WEB_STARBOARD_ID:?missing board ID}
      WEB_ONLY: ${WEB_ONLY:-false}
      SHARDS: "1"
      DEVELOPMENT: "false"
      RUST_LOG: info
    volumes:
      - ./www:/www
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
      - ./www:/srv:ro
      - certificates:/data
      - caddy_config:/config
volumes:
  pgdata:
  certificates:
  caddy_config:
```

Create the Caddy configuration. The allowlist excludes temporary files.

```bash
cat > Caddyfile <<'EOF'
{$DOMAIN} {
    root * /srv
    @site path / /index.html /feed.json
    handle @site {
        header Cache-Control "no-store"
        file_server
    }
    handle {
        respond 404
    }
}
EOF
sudo docker compose config --quiet
sudo docker compose pull db web
sudo docker compose build bot
sudo docker compose run --rm --no-deps web caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
```

A Rust release build may take several minutes. Build before scheduling downtime. Avoid sharing plain `docker compose config` output because it expands credentials.

## 4. Prepare an empty PostgreSQL 18 target

Start **only** the database. The bot applies SQLx migrations at startup, which would create conflicting tables before the restore.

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
mkdir -p ~/sobboard-backups
cd ~/sobboard-backups
cutover=$(mktemp -d "$HOME/sobboard-backups/cutover.XXXXXXXX")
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
pg_dump -Fc -f sobboard.dump
pg_restore --list sobboard.dump > contents.txt
sha256sum sobboard.dump > sobboard.sha256
scp sobboard.dump sobboard.sha256 check.sql source.txt YOUR_USER@YOUR_VPS:~/sobboard/
```

Replace `YOUR_USER@YOUR_VPS` with the SSH destination you used above. Check each command succeeded, especially the dump. This is a full database export including sequences and SQLx migration history. Keep the archive private and retain it off the VPS.

## 6. Restore and compare before starting the bot

**On the VPS** run the following. Never restore over an active or populated database.

```bash
cd ~/sobboard
chmod 600 sobboard.dump sobboard.sha256 source.txt check.sql
sha256sum -c sobboard.sha256
```

Continue only if the checksum reports OK. The restore uses a single transaction, so a failed restore rolls back. The new application role owns the restored objects. See [pg_restore options](https://www.postgresql.org/docs/18/app-pgrestore.html).

```bash
sudo docker compose exec -T db pg_restore -U starboard -d starboard \
  --no-owner --no-privileges --exit-on-error --single-transaction < sobboard.dump
sudo docker compose exec -T db psql -X -U starboard -d starboard \
  -At -v ON_ERROR_STOP=1 < check.sql > restored.txt
diff -u source.txt restored.txt
cat restored.txt
```

Expect no diff and all migrations marked `t`. If anything differs, leave both bots stopped and investigate. Confirm `WEB_STARBOARD_ID` matches the restored `sobboard` row. Fix .env now if necessary. Do not manually run `migrate.sql` or recreate the starboard.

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

Verify `/ping`, then use a manager account for `/starboards view name:sobboard`. Add a matching reaction to a fresh message and meet the configured threshold using eligible users. Confirm the Discord repost and the corresponding feed update. The exporter checks every five seconds, browsers every ten. Initial backfill may take longer. Only the latest 100 reposts are considered.

## 8. Serve the site over HTTPS

**Review the audience first.** This configuration makes the page and JSON public. Static files do not enforce Discord channel or role permissions. If you need restricted access, put the site behind authentication before exposing it. Serve only `www/`. Never serve the project, .env or database dump.

```bash
sudo docker compose up -d web
sudo docker compose logs --tail=50 web
curl -fsSI https://sob.example.com/
curl -fsSI https://sob.example.com/feed.json
```

Replace the example domain. Expect HTTP 200 and `Cache-Control: no-store`. Verify the page in a browser and test a score change or removal.

**Existing web server option.** Skip starting the web service if ports 80 or 443 are in use. Mount `~/sobboard/www` read-only into the existing web server container or use a dedicated web root accessible to the host service. For a host service, change the bot bind mount to an absolute path such as `/srv/sobboard/www:/www`, create it for UID 65532 as in step 2, then recreate the bot. Keep the parent secrets directory private. Configure TLS, disable caching of the JSON, and serve only the two generated files.

## 9. Operations and rollback

- For a quick shutdown of the public site, run `sudo docker compose stop web`. Stopping the bot leaves the last files on disk.
- For a failed migration before new writes, run `sudo docker compose stop web bot`, verify the VPS bot has stopped, then restart the old bot against the untouched local database. If the VPS has accepted new votes or changes, take a fresh VPS dump and reconcile or restore it into a separate local database before reverting. The original copy lacks those writes.
- If PostgreSQL fails authentication, check the role and original generated passwords. If the exporter cannot write, check the mount and directory ownership. If Discord rejects privileged intents, verify Server Members and Message Content in the original app's Developer Portal.
- Schedule backups and store encrypted copies off-host. A Docker volume alone is not a backup. Never run `docker compose down -v` on the production stack.

Take a backup before upgrades. Run from `~/sobboard` on the VPS.

```bash
(
  set -eu
  umask 077
  mkdir -p backups
  file="backups/sobboard-$(date -u +%Y%m%dT%H%M%SZ).dump"
  sudo docker compose exec -T db pg_dump -U starboard -Fc starboard > "$file.partial"
  sudo docker compose exec -T db pg_restore --list < "$file.partial" > /dev/null
  mv "$file.partial" "$file"
)
```

For subsequent updates, after checking the backup succeeded, run the commands below. The bot applies any pending SQLx migrations at startup. Preserve the deployment .env, Compose file, Caddyfile, and volumes.

```bash
git -C app pull --ff-only
sudo docker compose build bot
sudo docker compose up -d bot
sudo docker compose logs --tail=80 bot
```
