use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::{Arc, LazyLock},
    time::Duration,
};

use regex::Regex;
use serde::Serialize;
use tokio::fs;
use twilight_model::{
    channel::message::embed::Embed,
    id::{
        Id,
        marker::{GuildMarker, UserMarker},
    },
};
use twilight_util::snowflake::Snowflake;

use super::bot::StarboardBot;
use crate::{
    core::embedder::AttachmentHandle,
    database::Starboard,
    errors::StarboardResult,
    utils::{avatar::ImageHashAvatar, into_id::IntoId, message_link::fmt_message_link},
};

#[derive(Serialize)]
struct Post {
    url: String,
    time: i64,
    points: i16,
    author: String,
    avatar: Option<String>,
    text: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    mentions: BTreeMap<Id<UserMarker>, String>,
    image: Option<String>,
}

#[derive(Serialize)]
struct BoardFeed {
    id: i32,
    name: String,
    emojis: Vec<String>,
    posts: Vec<Post>,
}

fn mentioned_users(text: &str) -> BTreeSet<Id<UserMarker>> {
    static USER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<@!?([1-9][0-9]{0,19})>").unwrap());
    USER.captures_iter(text)
        .filter_map(|m| m[1].parse().ok())
        .collect()
}

async fn display_name(
    bot: &StarboardBot,
    guild: Id<GuildMarker>,
    id: Id<UserMarker>,
) -> Option<String> {
    if let Ok(Some(member)) = bot.cache.fog_member(bot, guild, id).await
        && let Some(nickname) = &member.nickname
    {
        return Some(nickname.clone());
    }
    let user = bot.cache.fog_user(bot, id).await.ok()??;
    Some(user.display_name().to_owned())
}

async fn mention_names(
    bot: &StarboardBot,
    guild: Id<GuildMarker>,
    text: &str,
) -> BTreeMap<Id<UserMarker>, String> {
    let mut names = BTreeMap::new();
    for id in mentioned_users(text) {
        if let Some(name) = display_name(bot, guild, id).await {
            names.insert(id, name);
        }
    }
    names
}

fn discord_image(url: &str) -> bool {
    url.starts_with("https://cdn.discordapp.com/")
        || url.starts_with("https://media.discordapp.net/")
}

// Replies precede the original embed, and link previews can follow it.
fn primary<'a>(embeds: &'a [Embed], original: &str) -> Option<&'a Embed> {
    embeds
        .iter()
        .find(|embed| embed.author.as_ref().and_then(|a| a.url.as_deref()) == Some(original))
}

fn embed_image(embed: &Embed) -> Option<String> {
    let image = embed.image.as_ref()?;
    image
        .proxy_url
        .as_ref()
        .filter(|url| discord_image(url))
        .or_else(|| discord_image(&image.url).then_some(&image.url))
        .cloned()
}

async fn snapshot(bot: &StarboardBot, id: i32) -> StarboardResult<Option<BoardFeed>> {
    let mut posts = Vec::new();
    let Some(board) = Starboard::get(&bot.pool, id).await? else {
        return Ok(None);
    };
    if !board.settings.enabled || board.settings.private || board.premium_locked {
        return Ok(None);
    }
    let guild = board.guild_id.into_id();
    let channel = board.channel_id.into_id();
    let web_only = bot.config.is_web_only(id);
    if !web_only && bot.cache.fog_channel_nsfw(bot, guild, channel).await? != Some(false) {
        return Ok(None);
    }
    let forum = bot.cache.is_channel_forum(guild, channel);
    let rows = sqlx::query_as::<_, (i64, i64, i64, Option<i64>, i16)>(
        "SELECT m.channel_id, m.message_id, m.author_id, s.starboard_message_id, s.last_known_point_count
         FROM starboard_messages s JOIN messages m USING (message_id)
         WHERE s.starboard_id = $1 AND m.guild_id = $2 AND NOT m.trashed AND NOT m.is_nsfw
         ORDER BY CASE WHEN $3 THEN m.message_id ELSE COALESCE(s.starboard_message_id, m.message_id) END DESC LIMIT 100",
    )
    .bind(id)
    .bind(board.guild_id)
    .bind(web_only)
    .fetch_all(&bot.pool)
    .await?;

    for (source, original, author_id, repost, points) in rows {
        let repost = repost.filter(|_| !web_only);
        let destination = match repost {
            None => source.into_id(),
            Some(id) if forum => id.into_id(),
            Some(_) => channel,
        };
        if repost.is_none()
            && bot.cache.fog_channel_nsfw(bot, guild, destination).await? != Some(false)
        {
            continue;
        }
        let message_id = repost.unwrap_or(original).into_id();
        let Some(message) = bot
            .cache
            .fog_message(bot, destination, message_id)
            .await?
            .into_option()
        else {
            continue;
        };
        let link = fmt_message_link(guild, source, original);
        let name = display_name(bot, guild, author_id.into_id()).await;
        if repost.is_none() {
            let image = message
                .attachments
                .iter()
                .filter(|a| !a.filename.starts_with("SPOILER_"))
                .map(AttachmentHandle::from_attachment)
                .find(|a| {
                    !a.is_spoiler
                        && discord_image(&a.url)
                        && a.content_type
                            .as_deref()
                            .is_some_and(|t| t.starts_with("image/"))
                })
                .map(|a| a.url)
                .or_else(|| message.embeds.iter().find_map(embed_image));
            posts.push(Post {
                url: link,
                time: message_id.timestamp(),
                points,
                author: name.unwrap_or_else(|| message.author.name.clone()),
                avatar: message
                    .author
                    .avatar
                    .map(|a| a.global_avatar(message.author_id)),
                text: message.content.clone(),
                mentions: mention_names(bot, guild, &message.content).await,
                image,
            });
            continue;
        }
        let Some(embed) = primary(&message.embeds, &link) else {
            continue;
        };
        let Some(author) = &embed.author else {
            continue;
        };
        let text = embed.description.clone().unwrap_or_default();
        posts.push(Post {
            url: fmt_message_link(guild, destination, message_id),
            time: message_id.timestamp(),
            points,
            author: name.unwrap_or_else(|| author.name.clone()),
            avatar: author.icon_url.clone().filter(|url| discord_image(url)),
            mentions: mention_names(bot, guild, &text).await,
            text,
            image: embed_image(embed),
        });
    }
    Ok(Some(BoardFeed {
        id,
        name: board.name,
        emojis: board.settings.upvote_emojis,
        posts,
    }))
}

async fn write_export(filename: &str, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all("www").await?;
    let temp = format!("www/.{filename}.tmp");
    fs::write(&temp, data).await?;
    fs::rename(&temp, format!("www/{filename}")).await
}

async fn publish_json(
    filename: &str,
    value: &impl Serialize,
    previous: &mut Vec<u8>,
) -> io::Result<()> {
    let data = serde_json::to_vec(value)?;
    if data != *previous {
        write_export(filename, &data).await?;
        *previous = data;
    }
    Ok(())
}

pub async fn run(bot: Arc<StarboardBot>) {
    let mut previous_boards = Vec::new();
    let mut previous_feed = Vec::new();
    let mut needs_index = true;
    loop {
        let mut boards = Vec::new();
        for &id in &bot.config.web_starboard_ids {
            match snapshot(&bot, id).await {
                Ok(Some(board)) => boards.push(board),
                Ok(None) => {}
                Err(err) => eprintln!("Could not read starboard {id} for web export: {err}"),
            }
        }
        let result = async {
            let first_id = bot.config.web_starboard_ids.first();
            let posts = boards
                .first()
                .filter(|board| Some(&board.id) == first_id)
                .map_or(&[][..], |board| board.posts.as_slice());
            publish_json("feed.json", &posts, &mut previous_feed).await?;
            publish_json("boards.json", &boards, &mut previous_boards).await?;
            if needs_index {
                write_export("index.html", include_bytes!("../../web/index.html")).await?;
                needs_index = false;
            }
            Ok::<_, io::Error>(())
        }
        .await;
        if let Err(err) = result {
            eprintln!("Could not update the starboard web export: {err}");
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

#[test]
fn selects_original_without_exporting_reply_or_external_images() -> serde_json::Result<()> {
    let embeds: Vec<Embed> = serde_json::from_str(
        r#"[
        {"type":"rich","author":{"name":"Reply","url":"https://discord.com/channels/1/2/3"}},
        {"type":"rich","author":{"name":"Original","url":"https://discord.com/channels/1/2/4"},"description":"hello"}
    ]"#,
    )?;
    let embed = primary(&embeds, "https://discord.com/channels/1/2/4");
    assert_eq!(embed.and_then(|e| e.description.as_deref()), Some("hello"));
    assert!(primary(&embeds, "https://discord.com/channels/1/2/5").is_none());
    assert!(discord_image(
        "https://cdn.discordapp.com/attachments/a.png"
    ));
    assert!(!discord_image(
        "https://cdn.discordapp.com.example.org/a.png"
    ));
    Ok(())
}

#[test]
fn parses_only_distinct_user_mentions() {
    let ids = mentioned_users(
        "<@123><@!123> <@!123456789012345678> <@&42> <#42> <@0> <@18446744073709551616>",
    );
    assert_eq!(
        ids,
        BTreeSet::from([Id::new(123), Id::new(123456789012345678)])
    );
}
