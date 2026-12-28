# Starboard operations

For the existing **rootless Podman** deployment with host-managed Caddy. See [installation and upgrades](../web/DEPLOY.md), [board and sign-in settings](../web/README.md), and the [development handoff](HANDOFF.md).

[Health](#health-and-maintenance) · [Updates](#update-the-application) · [Backups](#back-up-postgresql) · [Recovery](#restore-and-verify) · [Reset](#reset-data) · [Discord](#test-a-board) · [Troubleshooting](#troubleshooting)

## Health and maintenance

Use the designated service account's login shell (`sudo -u DEPLOY_USER -i` where authorized). Change to the deployment root containing `compose.yaml`, `.env`, `app/` and `www/`. Run commands in Bash. Stop on any error. Each rootless account has separate containers and volumes. If the expected containers are missing, check the account before starting anything.

```bash
whoami
podman ps -a
podman compose logs --tail 50 bot starboard-web
podman stats --no-stream
podman volume ls
```

Set the database container name or ID from `podman ps -a` in the current shell. Confirm it belongs to this deployment.

```bash
DB=sobboard-db
podman exec "$DB" pg_isready -h 127.0.0.1 -U postgres -d postgres
podman exec "$DB" psql -X -U starboard -d starboard -c 'SELECT current_database(), current_user, version()'
```

| Task | Command |
|---|---|
| Follow bot logs | `podman compose logs -f bot` |
| Restart the existing bot | `podman compose restart bot` |
| Apply changed bot environment | `podman compose up -d --force-recreate --no-deps bot` |
| Take the site offline | `podman compose stop starboard-web` |
| Open a database shell | `podman exec -it "$DB" psql -X -U starboard -d starboard` |
| Start a stopped stack | `podman compose up -d db`, wait for readiness, then `podman compose up -d bot starboard-web` |

Stopping the bot leaves the last export on disk. Only the exporter should write to `www/`. Leave its ownership, permissions, labels and Caddy configuration to the sysadmin. **Never run `podman compose down -v` on production.**

## Update the application

Check that `app/` is clean and tracks the intended branch. Back up before migrations. Leave PostgreSQL running. The current bot can serve while you build.

```bash
git -C app status -sb
git -C app pull --ff-only
podman compose build bot starboard-web
podman compose up -d --force-recreate --no-deps bot starboard-web
podman compose logs --tail 80 bot starboard-web
```

SQLx runs pending migrations on startup. Do not manually run `migrate.sql`. The bot embeds generated HTML, so frontend changes require [regenerating and committing the HTML](../web/README.md#editing-the-website) before deployment. Verify the shard connection, command registration, [sign-in](#website-and-export-permissions) and [one reaction](#test-a-board). Reactions during downtime may need a recount.

## Back up PostgreSQL

Set `DB` as above. Use a private directory outside the checkout and web root, with enough space for the archive. For a reset or final cutover, stop writers **before** taking the backup and keep them stopped until verification finishes.

```bash
umask 077
backup_dir=$(mktemp -d "$HOME/starboard-backup.XXXXXXXX")
backup="${backup_dir:?}/starboard.dump"
(
  set -eu
  podman exec "${DB:?set DB first}" pg_dump -U starboard -Fc starboard > "$backup.partial"
  podman exec -i "$DB" pg_restore --list < "$backup.partial" > /dev/null
  mv "$backup.partial" "$backup"
  cd "$backup_dir"
  sha256sum starboard.dump > starboard.sha256
  printf 'Backup ready at %s\n' "$backup"
)
```

Require a successful exit and the completion message. Listing checks only the archive directory. **Test a restore before deleting data.** Store encrypted copies off-host and back up the private deployment configuration separately. A database dump excludes cluster roles, credentials, Discord content and exported files. For a custom SSH port, use `scp -P PORT` for transfers and `ssh -p PORT` for login.

## Restore and verify

Use only a trusted archive. In a new shell, set `DB` and `backup_dir` to the correct container and backup directory. This procedure restores into a **new database**. It needs enough free space for another copy. If creation fails, stop. Do not reuse an existing target.

```bash
backup="${backup_dir:?set backup_dir first}/starboard.dump"
restore_db="starboard_check_$(date -u +%Y%m%d_%H%M%S)"
(
  set -eu
  (cd "$backup_dir" && sha256sum -c starboard.sha256)
  podman exec "${DB:?set DB first}" createdb -U postgres -O starboard -T template0 "$restore_db"
  podman exec -i "$DB" pg_restore -U starboard -d "$restore_db" --no-owner --no-privileges --single-transaction --exit-on-error < "$backup"
)
```

Run only after success. Compare the board settings, counts and SQLx history. With writes stopped and a fresh backup, expect no differences.

```bash
for database in starboard "$restore_db"; do
  podman exec "$DB" psql -XAt -v ON_ERROR_STOP=1 -U starboard -d "$database" \
    -c 'SELECT id,name,enabled,private,required,required_remove,self_vote,upvote_emojis FROM starboards ORDER BY id' \
    -c 'SELECT (SELECT count(*) FROM messages), (SELECT count(*) FROM votes), (SELECT count(*) FROM starboard_messages), (SELECT count(*) FROM members)' \
    -c 'SELECT version,success FROM _sqlx_migrations ORDER BY version' \
    > "$backup_dir/$database.txt" || break
done
diff -u "$backup_dir/starboard.txt" "$backup_dir/$restore_db.txt"
```

Check each query succeeded. For an older backup, compare against its recorded state and account for newer writes. For a rehearsal, remove only the disposable database once verified. Confirm its exact name before using `dropdb`.

For actual recovery, stop the web service and bot, preserve the current database and point the bot's `SB_DATABASE_URL` database component at the verified replacement. Recreate the bot, check migrations and exports, then restart the web service. Update your backup target if you keep the new name. Keep both copies until cutover is verified. Never run two gateway instances with the same token. See [pg_restore](https://www.postgresql.org/docs/18/app-pgrestore.html).

## Reset data

**Both options affect every guild in the database.** Neither removes Discord messages, reactions or assigned roles. For a single-board cleanup, do not use these commands. Confirm the board list first. Stop the site so stale exports cannot be served.

```bash
podman compose stop starboard-web bot
podman ps -a
```

Take a **new** [backup](#back-up-postgresql) and [verify the restore](#restore-and-verify). Then open the production database shell from the maintenance table. Run the following in psql and check the database and guilds.

```sql
SELECT current_database(), current_user;
SELECT guild_id, id, name FROM starboards ORDER BY guild_id, id;
```

Choose **one** option. Each leaves a transaction open for inspection. These operations lock tables. Finish promptly.

### A. Clear history and XP

Preserves boards, roles, filters, user accounts and other configuration. Clears all tracked messages, including moderation state, all votes and all board entries.

```sql
BEGIN;
TRUNCATE votes, starboard_messages, messages;
UPDATE members SET xp = 0;
SELECT count(*) FROM members WHERE xp <> 0;
```

### B. Factory reset

Deletes **all application data**, including boards, users, patron records, credits, premium state and settings. Keeps SQLx migration history. The explicit table list makes unexpected foreign key dependencies block the reset. Resetting sequences can reuse board IDs. Disable export or review all board mappings before publishing again.

```sql
BEGIN;
TRUNCATE guilds, users, patrons, members, starboards, overrides,
    permroles, permrole_starboards, autostar_channels, xproles, posroles,
    messages, starboard_messages, votes, exclusive_groups, filter_groups,
    filters, starboard_filter_groups, autostar_channel_filter_groups
    RESTART IDENTITY;
```

### Verify before committing

```sql
SELECT (SELECT count(*) FROM messages) AS messages,
       (SELECT count(*) FROM votes) AS votes,
       (SELECT count(*) FROM starboard_messages) AS posts;
SELECT id, name FROM starboards ORDER BY id;
```

Expect three zero counts. Option A retains the boards. Option B leaves none. Enter **`ROLLBACK;`** if anything is unexpected, or **`COMMIT;`** to finalize. Exit with `\q`. [PostgreSQL can roll back TRUNCATE before commit](https://www.postgresql.org/docs/18/sql-truncate.html).

Start the bot with `podman compose up -d --no-deps bot`. After a factory reset, recreate the boards and verify their database IDs. Confirm fresh, correct `boards.json` and `feed.json` before running `podman compose up -d --no-deps starboard-web`. If export is disabled, old files can remain. Keep the site offline until the exporter refreshes them.

## Test a board

1. Check `/ping` and `/starboards view name:BOARD`. Record the current emoji, thresholds and self-vote setting.
2. Prefer a fresh, non-sensitive message and enough eligible human voters. For a temporary single-user test on a test board, run `/starboards edit requirements name:BOARD required-remove:0` first, then `/starboards edit requirements name:BOARD required:1 self-vote:True`.
3. React with the configured emoji. Expect the website to update after the bot's five-second check and the browser's ten-second refresh. With `WEB_ONLY=true`, selected boards should produce no new Discord repost.
4. Remove the reaction. The entry should disappear when the score reaches the removal threshold. Restore the saved settings. If the original removal threshold was positive, raise the required score first. Use `/utils recount` with the message link for missed reactions if authorized.

## Troubleshooting

### Discord commands and votes

- If no commands appear, check the shard connection, `Successfully registered commands`, the selected Discord application and its server installation. Have the admin check the `applications.commands` scope and channel command access. Reload Discord.
- If only `/starboards` fails, check `STARBOARD_MANAGER_ROLE_IDS`. Empty or invalid lists deny all users. Discord can also restrict commands before the bot sees them. Changing [native command overrides](https://docs.discord.com/developers/interactions/application-commands#permissions) requires a sufficiently privileged user. The bot token alone cannot change them.
- In psql, inspect the board settings and individual vote counts without printing message text.

```sql
SELECT id, name, enabled, private, premium_locked, required, required_remove,
       self_vote, upvote_emojis FROM starboards ORDER BY id;
SELECT starboard_id, message_id, count(*) FILTER (WHERE NOT is_downvote) AS upvotes,
       count(*) FILTER (WHERE is_downvote) AS downvotes
FROM votes GROUP BY starboard_id, message_id ORDER BY message_id DESC LIMIT 10;
```

`messages` tracks originals. `votes` records accepted votes. `starboard_messages` records qualified entries keyed by board and original message. A NULL repost ID is valid for web-only entries. A NULL `required` disables automatic qualification. Check eligibility, overrides, emoji and source access. Private, disabled or premium-locked boards and trashed or NSFW content are excluded from export. Original content is fetched from Discord and may become unavailable.

### Compose and database startup

- Run `podman compose version` and `podman compose --env-file .env -f compose.yaml config > /dev/null` from the deployment root. Never paste expanded configuration or full container inspection output. Check required values privately, especially legacy required `WEB_STARBOARD_ID` substitutions. A nonempty `WEB_STARBOARD_IDS` takes precedence in the bot. Pass changed variables through the service environment and recreate that service.
- For missing credentials, check the private .env and its owner. Avoid printing secrets. The original provisioning script expects a 64-character lowercase hex `APP_PASSWORD`. Editing .env does not rotate the existing PostgreSQL password. Do not regenerate credentials to fix a parsing error.
- If a host psql command chooses the wrong socket or role, use the container shell above. For first-time setup only, start the database alone, verify readiness and inspect `\du` and `\l`. If the application role and database are absent, these separate commands avoid multiline shell quoting. At the hidden prompts enter the existing application password from the deployment configuration.

```bash
podman exec -it "$DB" createuser -U postgres --pwprompt starboard
podman exec "$DB" createdb -U postgres -O starboard -T template0 starboard
```

### Website and export permissions

Check the deployment account, the bot's mapped user and groups, and the relevant mounts. Substitute the bot container ID from `podman ps -a`.

```bash
BOT=sobboard-bot
id
ls -ldn www
test -w www && echo 'Host account can write'
podman top "$BOT" user huser group hgroup hgroups
podman inspect "$BOT" --format '{{json .Mounts}}'
podman info --format '{{.Host.OCIRuntime.Name}}'
command -v getenforce && getenforce
podman compose exec starboard-web sh -c 'test -r /srv/index.html && test -r /srv/feed.json && test -r /srv/boards.json'
```

- The bot needs a writable `./www:/www` bind mount. Preserve `userns_mode: "keep-id:uid=65532,gid=65532"` and `group_add: [keep-groups]`. The latter fixed this host's supplementary group access under [crun](https://docs.podman.io/en/stable/markdown/podman-run.1.html#group-add-group-keep-groups). The web service reads `./www:/srv:ro`. Its container user uses UID and GID 1000. See [rootless export access](../web/DEPLOY.md#export-access-under-rootless-podman). Escalate host permission issues to the sysadmin.
- Check both JSON endpoints anonymously on loopback and the public HTTPS hostname. Expect HTTP 401. A 401 alone does not prove the web service can read the files. Sign in, switch boards, sign out and recheck. If an anonymous request returns feed data, alert the sysadmin to remove direct static routes. Any valid Purdue Hackers ID can sign in. Discord channel permissions do not restrict the site.
- `boards.json` serves the picker. `feed.json` follows the first configured board. Verify the database IDs, deployed revision and exporter logs if a board is missing.

```bash
curl -sSI http://127.0.0.1:8080/boards.json
curl -sSI http://127.0.0.1:8080/feed.json
```

### Restart after reboot

Check the service account's user manager and restart unit.

```bash
loginctl show-user "$(whoami)" -p Linger
systemctl --user is-enabled podman-restart.service
```

If the sysadmin approves and the unit exists, enable lingering with `loginctl enable-linger "$(whoami)"` and enable the unit with `systemctl --user enable podman-restart.service`. Lingering alone does not start containers. If the user bus or unit is missing, coordinate user systemd or Quadlet setup with the sysadmin. Check [restart policy behavior](https://docs.podman.io/en/stable/markdown/podman-run.1.html#restart-policy) and verify all three services after the next scheduled reboot.
