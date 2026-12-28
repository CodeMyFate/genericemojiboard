# Starboard

The bot writes the site and feed to `www/` relative to its working directory. The Starboard web server serves those files to anyone who signs in with a Purdue Hackers ID.

Follow the [deployment guide](DEPLOY.md) for an upgrade or fresh installation. The bot writes the files, the Starboard web service handles sign-in, and Caddy routes the public hostname to that service.

## Enable a board

Publishing makes repost text, authors’ and mentioned users’ server nicknames, display names or usernames, avatars, scores, Discord links and image URLs visible to everyone who can access the site. Discord channel permissions and manager roles do not protect these files. Only select a board whose content can be shared with that audience.

1. Look up the board in the bot's PostgreSQL database.

   ```sql
   SELECT id, guild_id, name, channel_id, private FROM starboards;
   ```

2. Set `WEB_STARBOARD_ID=1` in the bot environment if the chosen board has database ID 1. This is the numeric board ID, separate from the Discord channel ID. Use `WEB_STARBOARD_IDS` to publish multiple boards. Leave both variables unset to disable export.
3. Build and start one instance of the bot from the repository root. The bot embeds the generated HTML at compile time.

   ```sh
   cargo build --locked
   ./target/debug/starboard
   ```

4. Once the bot connects, preview the generated site locally from another terminal. This loopback-only preview serves the raw export without sign-in. Use the hosting setup below to verify the ID flow.

   ```sh
   python3 -m http.server 8080 --bind 127.0.0.1 --directory www
   ```

   Open [localhost:8080](http://127.0.0.1:8080). Add a qualifying reaction, then check that the new card appears without reloading.

## Separate emoji boards

Create one Discord starboard per view and give it a name you want to see in the website's board picker, such as Stars, Fire, or Upvotes. Use `/starboards edit requirements` to set each board's `upvote-emojis`. Use ⭐ and 🔥 for the first two. For the custom Discord upvote emoji, pass its numeric Discord emoji ID. Set the vote threshold for each board as desired.

Use the database query above to find the board IDs and set `WEB_STARBOARD_IDS` in the bot environment. For example, `WEB_STARBOARD_IDS=1,2,3,4` would show four boards in that order if those are their IDs. A nonempty list takes precedence over `WEB_STARBOARD_ID`. The original `/feed.json` represents the first configured board. Opening `/` selects the first board. The picker links to lowercase board names such as `/starboard` or `/fireboard`. Spaces become hyphens. Duplicate, reserved and emoji-only names use `/board-<id>`. Renaming a board can change its URL.

The web service returns only the selected board’s posts and picker metadata at `/boards.json?board=/fireboard`. The original `/boards.json` still contains all boards. Both endpoints require Purdue Hackers ID sign-in.

If you deploy with Compose, use these entries under the bot service's `environment`. Older deployment files may require the singular variable with `${WEB_STARBOARD_ID:?missing board ID}`. Replace that line with the optional form below, or keep a valid `WEB_STARBOARD_ID` in the deployment `.env` alongside the list.

```yaml
WEB_STARBOARD_ID: "${WEB_STARBOARD_ID:-}"
WEB_STARBOARD_IDS: "${WEB_STARBOARD_IDS:-}"
```

Rebuild and recreate the bot and the web service when upgrading to the version with board selection. For subsequent changes to board IDs, recreate the bot with the updated environment.

## Web-only mode

Set `WEB_ONLY=true` alongside `WEB_STARBOARD_ID` or `WEB_STARBOARD_IDS` in the bot environment. For Compose, add `WEB_ONLY: "true"` under the bot service's `environment`. The default is false. Back up PostgreSQL before the first restart if the nullable repost ID migration is pending. SQLx applies the migration automatically.

This suppresses automatic Discord reposts, edits and deletions for the selected boards. Existing Discord posts remain. The site reads original messages, links to them and sorts by their creation time. Unavailable originals disappear from the feed. Ensure the bot can read the source channels and that their messages are suitable for the site's audience. If you turn web-only mode off, new qualifying posts resume Discord delivery. Entries without a repost ID remain web-only until they leave the board.

## Hosting with Purdue Hackers ID

1. In the [Purdue Hackers ID dashboard](https://id.purduehackers.com/), register a Starboard sign-in application. Enable the `openid` scope and register the exact redirect URI `https://YOUR_DOMAIN/callback`. For example, register `https://starboard.example.com/callback` for the public origin `https://starboard.example.com`. The web server supports public and confidential clients. A confidential client uses its secret with HTTP Basic authentication. [Purdue Hackers ID integration guide](https://github.com/purduehackers/id/blob/main/README.md)
2. Pass the following variables to the web service. With the provided Compose example, set `DOMAIN` in the deployment `.env` and Compose sets `STARBOARD_ORIGIN`. For a standalone `npm start`, export the variables into the process environment.

   | Variable | Value |
   | --- | --- |
   | `STARBOARD_ORIGIN` | Public HTTPS origin, such as `https://starboard.example.com`, without a trailing slash |
   | `PH_ID_CLIENT_ID` | Client ID from the dashboard |
   | `PH_ID_CLIENT_SECRET` | Client secret for a confidential client. Leave unset for a public client |
   | `STARBOARD_SESSION_SECRET` | Output of `openssl rand -hex 32` |
   | `STARBOARD_WWW` | Path to the export directory. The container defaults to `/srv` and a process started from `web/` defaults to `../www` |

3. Run the web service behind the site's HTTPS reverse proxy. Build the supplied container, or run `npm ci --omit=dev` and `npm start` from `web/` on Node.js 24. It listens on port 8080. Mount the bot export read-only into the web service. Route all paths for the hostname to this service. Remove any direct static routes or alternate public origins for `www/`, and invalidate previously cached copies if applicable. [Compose setup and Caddy handoff](DEPLOY.md#upgrade-an-existing-deployment)

Visitors without a session see sign-in on `/` and receive HTTP 401 from `/feed.json`. Any Purdue Hackers ID can sign in, including a self-created account. Starboard sessions expire after one hour.

The bot checks the newest 100 reposts every five seconds and replaces the feed atomically when it changes. Browsers check every ten seconds. Initial backfill can take longer as the bot fetches uncached reposts from Discord. In default mode it reads the main embed, skips quoted replies, and shows the primary Discord-hosted image when available. Media URLs can expire. The Discord link opens the repost.

Private, disabled and premium-locked boards produce an empty feed. NSFW and trashed entries are excluded. The last successful files remain on disk if the bot stops, export is disabled, or a refresh fails. To take the site offline, stop the web service. The sign-in gate protects the page and feed. Discord-hosted media and previously downloaded copies follow their own access rules.

## Editing the website

The Astro page lives in [`src/pages/index.astro`](src/pages/index.astro). The [Purdue Hackers component registry](https://components.purduehackers.com/) supplies the components in `src/components/ph/` and the theme in `src/ph.css`. The theme loads its fonts from the registry. [Ship](https://github.com/purduehackers/ship) remains an optional design reference.

Use Node.js 24. From the repository root, regenerate `web/index.html` after editing the frontend.

```sh
npm --prefix web ci
npm --prefix web run build
npm --prefix web test
```

Commit the generated HTML with the source edits and rebuild the bot. The existing Rust and container builds use the generated file directly.
