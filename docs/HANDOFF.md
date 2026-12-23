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
