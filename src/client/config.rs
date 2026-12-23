use std::env;

use dotenv::dotenv;
use twilight_model::id::{Id, marker::RoleMarker};

pub struct Config {
    pub token: String,
    pub patreon_token: Option<String>,
    pub shards: u32,
    pub db_url: String,
    pub db_connections: u32,
    pub error_channel: Option<u64>,
    pub development: bool,
    pub owner_ids: Vec<u64>,
    pub starboard_manager_role_ids: Vec<Id<RoleMarker>>,
    premium_guild_ids: Vec<i64>,
    pub bot_id: u64,
    pub web_only: bool,
    pub web_starboard_ids: Vec<i32>,
    pub main_guild: Option<u64>,
    pub patron_role: Option<u64>,
    pub supporter_role: Option<u64>,
    pub proxy: Option<String>,
}

impl Config {
    pub fn has_operator_premium(&self, guild_id: i64) -> bool {
        self.premium_guild_ids.contains(&guild_id)
    }

    pub fn is_web_only(&self, id: i32) -> bool {
        self.web_only && self.web_starboard_ids.contains(&id)
    }

    pub fn from_env() -> Result<Self, &'static str> {
        match dotenv() {
            Ok(_) => {}
            Err(why) => eprintln!("Failed to load .env: {why}"),
        };
        let token = env::var("DISCORD_TOKEN").expect("DISCORD_TOKEN not set");
        let patreon_token = env::var("PATREON_TOKEN").ok();
        let shards = env::var("SHARDS")
            .unwrap_or_else(|_| "1".to_string())
            .parse()
            .unwrap();
        let db_url = env::var("SB_DATABASE_URL").expect("No database url specified.");
        let db_connections = env::var("SB_MAX_DB_CONNECTIONS")
            .map(|v| v.parse().unwrap())
            .unwrap_or(10);
        let error_channel = env::var("ERROR_CHANNEL_ID")
            .ok()
            .map(|v| v.parse().expect("Invalid ID for error log channel."));
        let development = env::var("DEVELOPMENT")
            .unwrap_or_else(|_| "false".to_string())
            .parse()
            .expect("Invalid boolean for DEVELOPMENT.");
        let owner_ids = env::var("OWNER_IDS").ok().map(|var| {
            var.split(',')
                .map(|item| item.trim().parse().expect("invalid owner id"))
                .collect()
        });
        let starboard_manager_role_ids =
            parse_manager_roles(&env::var("STARBOARD_MANAGER_ROLE_IDS").unwrap_or_default());
        let premium_guild_ids =
            parse_premium_guild_ids(&env::var("PREMIUM_GUILD_IDS").unwrap_or_default())?;
        let web_starboard_ids = match env::var("WEB_STARBOARD_IDS") {
            Ok(value) if !value.trim().is_empty() => parse_web_starboard_ids(&value)?,
            _ => match env::var("WEB_STARBOARD_ID") {
                Ok(value) => match value.trim().parse::<i32>() {
                    Ok(id) if id > 0 => vec![id],
                    _ => {
                        eprintln!("Invalid WEB_STARBOARD_ID. Web export disabled.");
                        Vec::new()
                    }
                },
                Err(_) => Vec::new(),
            },
        };
        let web_only = match env::var("WEB_ONLY").as_deref() {
            Ok("true") if !web_starboard_ids.is_empty() => true,
            Ok("true") => return Err("WEB_ONLY requires WEB_STARBOARD_ID or WEB_STARBOARD_IDS"),
            Ok("false") | Err(env::VarError::NotPresent) => false,
            _ => return Err("WEB_ONLY must be true or false"),
        };
        let bot_id = env::var("BOT_ID")
            .expect("No BOT_ID.")
            .parse()
            .expect("Invalid BOT_ID");

        let main_guild = env::var("MAIN_GUILD").ok().map(|v| v.parse().unwrap());
        let patron_role = env::var("PATRON_ROLE").ok().map(|v| v.parse().unwrap());
        let supporter_role = env::var("SUPPORTER_ROLE").ok().map(|v| v.parse().unwrap());

        let proxy = env::var("PROXY").ok();

        Ok(Config {
            token,
            patreon_token,
            shards,
            db_url,
            db_connections,
            error_channel,
            development,
            owner_ids: owner_ids.unwrap_or_default(),
            starboard_manager_role_ids,
            premium_guild_ids,
            bot_id,
            web_only,
            web_starboard_ids,
            main_guild,
            patron_role,
            supporter_role,
            proxy,
        })
    }
}

fn parse_premium_guild_ids(value: &str) -> Result<Vec<i64>, &'static str> {
    if value.trim().is_empty() {
        return Ok(Vec::new());
    }
    value
        .split(',')
        .map(|id| {
            id.trim()
                .parse::<i64>()
                .ok()
                .filter(|&id| id > 0)
                .ok_or("PREMIUM_GUILD_IDS must contain comma-separated positive Discord server IDs")
        })
        .collect()
}

#[test]
fn premium_guild_ids_accept_only_positive_discord_ids() {
    assert_eq!(parse_premium_guild_ids(""), Ok(vec![]));
    assert_eq!(
        parse_premium_guild_ids("123456789012345678, 234567890123456789"),
        Ok(vec![123456789012345678, 234567890123456789])
    );
    assert!(parse_premium_guild_ids("1,,2").is_err());
    assert!(parse_premium_guild_ids("0").is_err());
}

fn parse_web_starboard_ids(value: &str) -> Result<Vec<i32>, &'static str> {
    let mut ids = Vec::new();
    for value in value.split(',') {
        let id = value
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|&id| id > 0)
            .ok_or("WEB_STARBOARD_IDS must contain comma-separated positive board IDs")?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

#[test]
fn web_board_ids_preserve_order_and_reject_invalid_ids() {
    assert_eq!(parse_web_starboard_ids("3, 2, 3, 1"), Ok(vec![3, 2, 1]));
    assert!(parse_web_starboard_ids("1,,2").is_err());
    assert!(parse_web_starboard_ids("1,0").is_err());
}

fn parse_manager_roles(value: &str) -> Vec<Id<RoleMarker>> {
    value
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .unwrap_or_else(|err| {
            eprintln!("Invalid ID in STARBOARD_MANAGER_ROLE_IDS ({err}). Disabling /starboards.");
            Vec::new()
        })
}

#[test]
fn manager_roles_reject_invalid_lists() {
    assert_eq!(parse_manager_roles("1, 2"), [Id::new(1), Id::new(2)]);
    assert!(parse_manager_roles("").is_empty());
    assert!(parse_manager_roles("1,invalid").is_empty());
    assert!(parse_manager_roles("0").is_empty());
}
