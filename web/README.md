# Sobboard

The bot writes a static site to `www/` relative to its working directory. Serve that directory alone. The browser needs no bot token, database credentials, Node.js, or API server.

For a fresh VPS and an existing database, follow the [installation and migration guide](DEPLOY.md).

## Enable a board

Publishing makes repost text, author names, avatars, scores, Discord links and image URLs visible to everyone who can access the site. Discord channel permissions and manager roles do not protect these files. Only select a board whose content can be shared with that audience.

1. Look up the board in the bot's PostgreSQL database.

   ```sql
   SELECT id, guild_id, name, channel_id, private FROM starboards;
   ```

2. Set `WEB_STARBOARD_ID=1` in the bot environment if the chosen board has database ID 1. This is the numeric board ID, separate from the Discord channel ID. Leave the variable unset to disable export.
3. Build and start one instance of the bot from the repository root. The bot embeds the generated HTML at compile time.

   ```sh
   cargo build --locked
   ./target/debug/starboard
   ```

4. Once the bot connects, preview the generated site from another terminal.

   ```sh
   python3 -m http.server 8080 --bind 127.0.0.1 --directory www
   ```

   Open [localhost:8080](http://127.0.0.1:8080). Add a qualifying reaction, then check that the new card appears without reloading.

## Web-only mode

Set `WEB_ONLY=true` alongside `WEB_STARBOARD_ID` in the bot environment. For Compose, add `WEB_ONLY: "true"` under the bot service's `environment`. The default is false. Back up PostgreSQL before the first restart. SQLx applies the nullable repost ID migration automatically.

This suppresses automatic Discord reposts, edits and deletions for the selected board only. Existing Discord posts remain. The site reads original messages, links to them and sorts by their creation time. Unavailable originals disappear from the feed. Ensure the bot can read the source channels and that their messages are suitable for the site's audience. If you turn web-only mode off, new qualifying posts resume Discord delivery. Entries without a repost ID remain web-only until they leave the board.

## Hosting

Point a static server at `www/` or share that folder with your web host. For a container, mount a writable directory at `/www` for the bot's nonroot user (UID 65532) and mount it read-only for the web server. Use a dedicated directory because the exporter owns `index.html` and `feed.json`. Disable caching for `feed.json`. A separate host that only receives a one-time copy will need ongoing file synchronization.

The bot checks the newest 100 reposts every five seconds and replaces the feed atomically when it changes. Browsers check every ten seconds. Initial backfill can take longer as the bot fetches uncached reposts from Discord. In default mode it reads the main embed, skips quoted replies, and shows the primary Discord-hosted image when available. Media URLs can expire. The Discord link opens the repost.

Private, disabled and premium-locked boards produce an empty feed. NSFW and trashed entries are excluded. The last successful files remain on disk if the bot stops, export is disabled, or a refresh fails. To take the site offline, stop serving those files and clear any cached copies.

## Editing the website

The Astro page lives in [`src/pages/index.astro`](src/pages/index.astro). The [Purdue Hackers component registry](https://components.purduehackers.com/) supplies the components in `src/components/ph/` and the theme in `src/ph.css`. The theme loads its fonts from the registry. [Ship](https://github.com/purduehackers/ship) remains an optional design reference.

Use Node.js 22.12 or newer. From the repository root, regenerate `web/index.html` after editing the frontend.

```sh
npm --prefix web ci
npm --prefix web run build
```

Commit the generated HTML with the source edits and rebuild the bot. The existing Rust and container builds use the generated file directly.
