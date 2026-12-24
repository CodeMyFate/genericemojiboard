# Starboard development handoff

Updated 2026-12-22. Work on `feature/sobboard-web`. The last application commit at handoff was `4790145`. The web features are on that branch. Production runs on a Linux server. Windows is for development only.

## Moving to Windows

The working tree was clean before this document, with no stashes or untracked source files. The feature branch matched its local origin tracking ref. Push this commit from the old checkout before switching machines.

```sh
git push origin feature/sobboard-web
```

In an existing clean Windows clone, run the following from the repository root. A fresh clone can use `git clone --branch feature/sobboard-web <repository-url>` instead. Set up Git authentication separately.

```powershell
git fetch origin
git switch feature/sobboard-web
git pull --ff-only
git status -sb
git log -1 --oneline
```

- Editing only requires Git and an editor. Preserve LF line endings, especially in migrations and Rust SQL strings. For a fresh Windows checkout use `git -c core.autocrlf=input clone --branch feature/sobboard-web <repository-url>`. Never rewrite an applied migration. SQLx checks its checksum.
- For local Rust builds and tests use Linux, such as [WSL2](https://learn.microsoft.com/en-us/windows/wsl/install). [The runner](../src/client/runner.rs) imports Unix signals unconditionally. A native Windows build would need portability changes even for tests. If using WSL, clone inside its Linux filesystem and open that checkout in your editor.
- Git includes the Rust code, Cargo.lock, .cargo configuration, .sqlx query metadata, migrations, HTML and Containerfile. The reference submodule is optional. Use `git submodule update --init web/ship` only to inspect upstream Ship.
- Leave `target/` and `www/` behind. Both regenerate. No local .env was found. Keep tokens, passwords, runtime configuration, database dumps, private keys and real feed content out of Git. Provision Git and server access separately if needed. Production requires no database transfer, restart, or new Discord bot for this move.

## Build and test

The Containerfile uses Rust 1.100. The development checkout used stable Rust 1.100.1. Install a Linux compiler toolchain, CMake, pkg-config and Rust via rustup for local checks. The optional rust-analyzer configuration requests nightly. Run these in Bash from the repository root.

```bash
export SQLX_OFFLINE=true
cargo test --locked
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo build --locked
```

SQLx offline mode uses tracked metadata. Cargo can still download dependencies on first use. At handoff, a tracked-files-only Linux checkout passed four tests with cached dependencies and no credentials, submodule contents or database. One PostgreSQL test is ignored by default.

For schema work, use disposable PostgreSQL 18 and a matching SQLx CLI. Set `DATABASE_URL` to the disposable database, unset `SQLX_OFFLINE`, apply new migrations with `cargo sqlx migrate run`, and run `cargo sqlx prepare`. Commit affected .sqlx files. The ignored test needs a role allowed to create test databases. Run it with `cargo test --locked web_entries_update -- --ignored`. Never use production for these tests. There is no separate development bot. Avoid starting another gateway instance with the production token.

## What changed and why

- **Bot utilities** (`85f606b`). Startup reports common PostgreSQL failures without exposing connection strings. The avatar operation is CLI-only. `./target/debug/starboard --set-avatar filename.gif` requires one GIF and an exported `DISCORD_TOKEN`. It changes the live Discord avatar. There is no fallback filename or avatar slash command.
- **Command access** (`f071f90`, `0021663`). Commands register globally on gateway Ready, including development mode. Check for successful registration and try `/ping`. The operator lacks server integration permissions. Only `/starboards` dropped the default Manage Channels requirement. [Interaction dispatch](../src/interactions/handle.rs) checks the member's roles against comma-separated `STARBOARD_MANAGER_ROLE_IDS` before execution and autocomplete. Empty or malformed lists deny everyone, including administrators. Unauthorized users may see the command but receive a private denial and no suggestions. Discord's own restrictions still apply. `/permroles` controls voting and XP eligibility.
- **Debug stack overflow** (`4ef8673`). Running `/starboards create` overflowed a Tokio worker after registration. [Command dispatch](../src/interactions/commands/handle.rs) now constructs and boxes only the selected future in a separate function. Measured debug dispatch stack use dropped from about 1,288 KiB to 120 KiB.
- **Reaction troubleshooting**. PostgreSQL showed accepted votes. The original threshold was three, later unset. A NULL `required` disables automatic qualification. The configured emoji was 😭 and self-votes were excluded. The test used a threshold of one and allowed self-votes. Use `/starboards view` with the configured board name to check the production settings. A score at or below `required_remove` removes an entry. Test using a fresh message and enough eligible human voters. Recount missed reactions with `/utils recount` if authorized.
- **Website** (`99adf9c`, `45576ec`, `4f1973d`). Purdue Hackers Ship is pinned as a reference under `web/ship`. No license file was found in that checkout. [Starboard's page](../web/index.html) uses original artwork and a responsive card layout with Latest and Top sorting. HTML is embedded at compile time, so rebuild after frontend changes. A separate Node web service controls access to the bot's export. Desktop and mobile checks used synthetic posts.
- **Web-only delivery** (`4790145`). The original exporter read Discord repost embeds. [The migration](../migrations/20261222000000_web_only_starboards.sql) allows NULL repost IDs while preserving existing IDs and the unique index. The composite key of original message and board identifies entries for score changes and removal. No extra table or publication timestamp was added.

## Current behavior and verification

[Publication logic](../src/core/starboard/handle.rs) still enforces voting, thresholds, moderation and exclusive groups. `WEB_STARBOARD_ID` selects a numeric database board ID. `WEB_ONLY=true` suppresses automatic Discord sends, edits, deletes and repost reactions only for that board. It defaults to false and requires a valid board ID. Other boards and interactive commands retain their existing behavior. Historical Discord reposts remain. Removing a historical repost in web-only mode detaches its ID. Disabling web-only mode resumes reposting for newly qualifying entries.

[The exporter](../src/client/web.rs) checks up to 100 entries every five seconds and atomically replaces changed JSON. Browsers refresh every ten seconds. Web-only mode reads the original Discord messages and sorts by original creation time. PostgreSQL stores metadata, votes and scores. It does not archive message text or attachments. Inaccessible or deleted originals may disappear and media URLs can expire.

Private, disabled and premium-locked boards are excluded, as are trashed and NSFW entries. Anyone with a valid Purdue Hackers ID session can access the page and feed. Stopping the bot can leave the last feed online.

Disposable PostgreSQL checks covered migration with historical rows, multiple NULL IDs, independent updates and removal, export, filtering and simulated voting. Live deployment and the filesystem fix were confirmed by the operator. **The later web-only rollout and database reset were discussed but not confirmed.** Check the running revision, mode and migration history before assuming either happened.

## Production operations

The server uses rootless Podman with an existing sysadmin-managed Caddy installation. Start with the [upgrade steps for the existing deployment](../web/DEPLOY.md#upgrade-an-existing-deployment).

- The deployment root contains `app/` (the Git clone), a private .env, a separate production compose.yaml and the sysadmin-managed `www/`. Only the exporter should write its generated files there. The web service mounts the export read-only. Share the [Caddy handoff](../web/DEPLOY.md#caddy-handoff-for-the-sysadmin) with the sysadmin and verify the public hostname after the change.
- Run Podman as the deployment user. The existing writable bind mount maps `./www` to `/www`. Preserve `userns_mode: "keep-id:uid=65532,gid=65532"` and `group_add: [keep-groups]`. Supplementary group access resolved the export permission failure. Preserve the existing Compose provider and runtime settings.
- The database service uses PostgreSQL 18 in a persistent volume. The bot uses an application role and the internal database hostname. Keep the existing admin and application passwords. Earlier Compose interpolation errors were addressed by checking required variables separately and simplifying interpolation. Never share expanded Compose output. The container receives environment variables directly. A missing .env file warning or unused Patreon warning alone does not imply startup failure.
- The bot service receives `DISCORD_TOKEN`, `BOT_ID`, manager roles, database connection settings, shard count, development mode, web board ID and the optional web-only flag. The web service receives the public origin, Purdue Hackers ID client credentials, and the session secret through its own Compose environment mapping. [Web service variables](../web/README.md#hosting-with-purdue-hackers-id)

Run updates from the deployment root. Check the tracked branch, take a verified backup before schema changes, and stop on errors.

```bash
git -C app pull --ff-only
podman compose build bot starboard-web
podman compose up -d --force-recreate --no-deps bot starboard-web
podman compose logs --tail 50 bot starboard-web
```

The old bot can serve during compilation. SQLx applies pending migrations automatically on startup. Verify the startup logs, migration success, board settings, and one eligible reaction. In web-only mode expect the website to update without a new Discord repost. A restart may miss reactions.

## Data migration, recovery and reset

- The initial migration used a full custom-format pg_dump, checksum, SSH transfer and a single-transaction pg_restore into an empty application-owned database before bot startup. Compare board settings, message, vote, member and repost counts and SQLx history. Confirm the correct source host, port, database and role explicitly. Local socket defaults previously selected the wrong database. For the custom SSH port use `ssh -p <port>` and `scp -P <port>`.
- Before destructive work, stop the bot, leave the database running, and save a fresh private backup outside the checkout and web root. Check the dump exit status, inspect the archive with pg_restore, and verify a restore in isolation. Keep a protected off-host copy. Never delete the production volume when updating. Reconcile newer writes before reverting to an older database.
- The proposed history reset clears votes, starboard entries, tracked messages and member XP while retaining configuration. A factory reset also removes boards, users, filters, overrides and related records. The earlier whole-table instructions affect **every guild**. Confirm scope and backups before proceeding. Neither reset removes Discord history or existing reactions. Restarting the exporter refreshes the static feed.

No production hostnames, account names, private paths, Discord IDs, tokens, passwords, message contents or backup contents are included here.

## December 23–24, 2026 follow-up

The latest implementation commit at this follow-up is `bc97ff7` on `feature/sobboard-web`. The sections below supplement the original handoff. The website and Purdue Hackers ID application are called **Starboard**. The site rename requires no change to existing Discord board names, database IDs, or deployment directory names.

### Purdue Hackers ID and Caddy

- `f7eab65` added the Node 24 `starboard-web` service. The bot writes its exports and the web service checks the browser session before serving them. Anyone who signs in with a valid Purdue Hackers ID can view the site, including someone who registered their own ID. The initial proposal to maintain a separate membership roster was dropped.
- Register the web application as **Starboard** with the `openid` scope and an exact HTTPS `/callback` URL. Choose **Confidential** for production and leave Device sign-in off. Public clients are also supported. Pass the client ID, optional client secret, public origin, and generated session secret to the web service through its Compose environment. [ID registration and service configuration](../web/README.md#hosting-with-purdue-hackers-id)
- The sign-in flow uses OIDC authorization code with PKCE, state, and nonce. Starboard sessions last one hour. A sign-out bug was fixed by keeping the same-origin referrer policy on the board page so browsers send the expected Origin on the logout POST. Callback responses retain the no-referrer policy. Both client types passed mocked-provider integration tests, and the login redirect was checked using live issuer discovery.
- The sysadmin manages Caddy on the host. Keep the service's published port on loopback and have the sysadmin send the entire Starboard hostname to it, including `/boards.json`. The sysadmin validates and reloads the active configuration and removes direct static export routes. The Docker Compose Caddy validation command applies only when Caddy runs in that Compose project. [Caddy handoff for the sysadmin](../web/DEPLOY.md#caddy-handoff-for-the-sysadmin)
- Before the proxy cutover, verify the web container can read `/srv/index.html`, `/srv/feed.json`, and, on the multi-board release, `/srv/boards.json`. Anonymous HTTP requests to either JSON endpoint should return 401. The service checks the session before opening the file, so verify both HTTP status and file access. After the cutover, test the public hostname in a private browser window, sign in, switch boards, sign out, and confirm the JSON endpoints are protected again. A local 401 was observed during rollout. The final public Caddy cutover and a complete production sign-in were still unconfirmed in this conversation.

### Rootless Podman account migration

- The sysadmin requires running all production container commands from the designated service account's login shell using `sudo -u DEPLOY_USER -i`. Change back to the deployment directory after entering that shell. Rootless Podman keeps each user's containers, images, and named volumes separate. Check container ownership from the correct account. A loopback response alone cannot tell you which user owns the listener.
- The service account initially had no containers and Podman warned about an unavailable systemd user session. A subsequent build failed in `crun` with an sd-bus authentication error before Cargo started. Check `systemctl --user show-environment` from the service account with `XDG_RUNTIME_DIR` pointing to `/run/user/$(id -u)` and `DBUS_SESSION_BUS_ADDRESS` pointing at that directory's `bus` socket. Have the sysadmin provision the user manager or enable lingering if needed on that host.
- `2210f2a` fixed a Node startup failure when the image's non-root user could not open `/app/server.mjs`. The web Containerfile now sets file modes explicitly and imports the server module as `node` during the build. For a separate failure reading `/srv`, confirm the host exporter produced the files. Where needed, use `userns_mode: "keep-id:uid=1000,gid=1000"` for the web service and preserve supplementary groups with `group_add: [keep-groups]` under the bot's existing runtime. Keep the web export mount read-only. [Rootless export troubleshooting](../web/DEPLOY.md#export-access-under-rootless-podman)
- The host's external Compose provider rejected `podman compose ps -a` and `up --wait`. Use `podman ps -a` directly. Start the database alone with `podman compose up -d db`, then check `pg_isready` before provisioning or restoring. Keep the bot stopped against the new database until data validation is complete.
- The account migration used an application-owned PostgreSQL database in a separate rootless volume. Stop the old bot before the final custom-format dump, keep the old database available for comparison, and keep the backup and old volume for rollback. Use the service account's container ID for the destination. A multiline restore routed through the Compose wrapper produced a literal space as an archive filename. Streaming through native `podman exec -i` avoided that wrapper issue. Keep the private backup in the source operator's shell and let that shell open the file for redirection.

  ```sh
  sudo -u DEPLOY_USER -i podman exec -i NEW_DB_CONTAINER \
    pg_restore -U starboard -d starboard --no-owner --no-privileges \
    --single-transaction --exit-on-error < "$backup"
  ```

- A retry reported that `_sqlx_migrations` already existed. Do a read-only comparison before attempting another restore. The operator reported matching board, message, vote, and migration counts in both databases. The posted settings showed the expected board configuration and 11 successful migrations. The repeated restore used a single transaction and did not overwrite the existing target. Preserve both database copies until the new deployment is verified.
- Rebuild from the deployment directory and recreate only `bot` and `starboard-web` with `--no-deps` for ordinary application updates. During one recreate, Podman fell back to SIGKILL after the web service did not stop within ten seconds. Check the replacement containers and their logs before testing. Leave PostgreSQL running for ordinary application updates.

### Separate board views and premium

- `bc97ff7` added the board picker and the signed-in `/boards.json` feed. Each selected Discord board has its own Latest and Top view. The intended setup uses separate boards for 😭, ⭐, 🔥, and a server-specific Reddit-style upvote emoji. Configure voting with `/starboards edit requirements` and pass the custom emoji's numeric Discord emoji ID in `upvote-emojis`. Use the actual database board IDs in the export list. [Separate emoji board setup](../web/README.md#separate-emoji-boards)
- The bot publishes boards in the order listed in `WEB_STARBOARD_IDS`, which takes precedence over singular `WEB_STARBOARD_ID`. `/feed.json` still represents the first configured board. With `WEB_ONLY=true`, the web-only behavior now applies to every selected board. Preserve the old singular value if an older production Compose file still requires it through `${WEB_STARBOARD_ID:?missing board ID}`, or update the mapping to the optional form. Pass the plural variable explicitly under `bot.environment`. A Compose interpolation error can block even a database command if the old required variable is missing.
- If there is no `www/boards.json`, verify the deployment checkout actually includes `bc97ff7` or later before rebuilding. The first rebuild used an older published revision because the multi-board changes were staged locally. After the newer revision was deployed, the file was observed with one board. When the list is shorter than expected, inspect only the running bot's `WEB_STARBOARD_ID`, `WEB_STARBOARD_IDS`, and `WEB_ONLY` environment entries. Then check the missing boards for `enabled=true`, `private=false`, and `premium_locked=false`. With Discord reposting enabled, the bot also needs to resolve the destination channel as non-NSFW. Review exporter logs for board-specific failures.
- The standard board cap rose from three to four. `PREMIUM_GUILD_IDS` grants operator premium to listed Discord servers while they are on the list, without charging credits or changing any stored expiration. Pass it through the bot service's environment and recreate the bot. Use `/premium info` to verify the grant and `/premium-locks refresh` to apply it to existing boards or channels. A server removed from the list may need the same refresh. Premium caps still apply, including 20 boards, 50 AutoStar channels, and 20 vote emojis. There is no global grant setting. [Operator premium setup](../README.md#grant-premium-to-specific-discord-servers)
- On a deployment that predates the allowlist, `/premium redeem months:1` spends three credits for 31 days. The operator can also grant a future expiration by updating `guilds.premium_end` for one verified Discord server ID while preserving any later expiration. Restart the bot to clear its cached status and run `/premium-locks refresh` if necessary. The allowlist and multi-board changes require no additional database migration.
- Local checks passed for the Astro build, signed-in access to both JSON endpoints, the bot's offline Rust tests, and switching among synthetic boards with a custom emoji image. The standard Rust run skips the existing PostgreSQL integration test unless explicitly enabled with a disposable database.
