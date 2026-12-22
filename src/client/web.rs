use std::{sync::Arc, time::Duration};

use serde::Serialize;
use tokio::fs;
use twilight_model::channel::message::embed::Embed;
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
    image: Option<String>,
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

async fn snapshot(bot: &StarboardBot, id: i32) -> StarboardResult<Vec<Post>> {
    let mut posts = Vec::new();
    let Some(board) = Starboard::get(&bot.pool, id).await? else {
        return Ok(posts);
    };
    if !board.settings.enabled || board.settings.private || board.premium_locked {
        return Ok(posts);
    }
    let guild = board.guild_id.into_id();
    let channel = board.channel_id.into_id();
    let web_only = bot.config.is_web_only(id);
    if !web_only && bot.cache.fog_channel_nsfw(bot, guild, channel).await? != Some(false) {
        return Ok(posts);
    }
    let forum = bot.cache.is_channel_forum(guild, channel);
    let rows = sqlx::query_as::<_, (i64, i64, Option<i64>, i16)>(
        "SELECT m.channel_id, m.message_id, s.starboard_message_id, s.last_known_point_count
         FROM starboard_messages s JOIN messages m USING (message_id)
         WHERE s.starboard_id = $1 AND m.guild_id = $2 AND NOT m.trashed AND NOT m.is_nsfw
         ORDER BY CASE WHEN $3 THEN m.message_id ELSE COALESCE(s.starboard_message_id, m.message_id) END DESC LIMIT 100",
    )
    .bind(id)
    .bind(board.guild_id)
    .bind(web_only)
    .fetch_all(&bot.pool)
    .await?;

    for (source, original, repost, points) in rows {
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
                author: message.author.name.clone(),
                avatar: message
                    .author
                    .avatar
                    .map(|a| a.global_avatar(message.author_id)),
                text: message.content.clone(),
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
        posts.push(Post {
            url: fmt_message_link(guild, destination, message_id),
            time: message_id.timestamp(),
            points,
            author: author.name.clone(),
            avatar: author.icon_url.clone().filter(|url| discord_image(url)),
            text: embed.description.clone().unwrap_or_default(),
            image: embed_image(embed),
        });
    }
    Ok(posts)
}

async fn publish(
    bot: &StarboardBot,
    id: i32,
    previous: &mut Vec<u8>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let data = serde_json::to_vec(&snapshot(bot, id).await?)?;
    if data != *previous {
        fs::create_dir_all("www").await?;
        if previous.is_empty() {
            fs::write("www/.index.tmp", include_bytes!("../../web/index.html")).await?;
            fs::rename("www/.index.tmp", "www/index.html").await?;
        }
        fs::write("www/.feed.tmp", &data).await?;
        fs::rename("www/.feed.tmp", "www/feed.json").await?;
        *previous = data;
    }
    Ok(())
}

pub async fn run(bot: Arc<StarboardBot>, id: i32) {
    let mut previous = Vec::new();
    loop {
        if let Err(err) = publish(&bot, id, &mut previous).await {
            eprintln!("Could not update www for starboard {id}: {err}");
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
