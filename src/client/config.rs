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
    pub bot_id: u64,
    pub web_only: bool,
    pub web_starboard_id: Option<i32>,
    pub main_guild: Option<u64>,
    pub patron_role: Option<u64>,
    pub supporter_role: Option<u64>,
    pub proxy: Option<String>,
}

impl Config {
    pub fn is_web_only(&self, id: i32) -> bool {
        self.web_only && self.web_starboard_id == Some(id)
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
        let web_starboard_id =
            env::var("WEB_STARBOARD_ID")
                .ok()
                .and_then(|value| match value.trim().parse::<i32>() {
                    Ok(id) if id > 0 => Some(id),
                    _ => {
                        eprintln!("Invalid WEB_STARBOARD_ID. Web export disabled.");
                        None
                    }
                });
        let web_only = match env::var("WEB_ONLY").as_deref() {
            Ok("true") if web_starboard_id.is_some() => true,
            Ok("true") => return Err("WEB_ONLY requires a valid WEB_STARBOARD_ID"),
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
            bot_id,
            web_only,
            web_starboard_id,
            main_guild,
            patron_role,
            supporter_role,
            proxy,
        })
    }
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
