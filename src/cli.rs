use std::process::ExitCode;

use base64::{Engine, engine::general_purpose::STANDARD};
use twilight_http::Client;

fn gif_uri(gif: &[u8]) -> Result<String, &'static str> {
    if !gif.starts_with(b"GIF89a") && !gif.starts_with(b"GIF87a") {
        return Err("Provided `.gif` file is not a valid GIF for a bot PFP.");
    }
    Ok(format!("data:image/gif;base64,{}", STANDARD.encode(gif)))
}

async fn set_avatar(
    http: &Client,
    filename: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let gif = tokio::fs::read(filename).await?;
    let avatar = gif_uri(&gif)?;
    http.update_current_user().avatar(Some(&avatar)).await?;
    Ok(())
}

pub async fn set_avatar_cli(filename: &str) -> ExitCode {
    let Ok(token) = std::env::var("DISCORD_TOKEN") else {
        eprintln!("DISCORD_TOKEN is missing");
        return ExitCode::FAILURE;
    };
    if let Err(err) = set_avatar(&Client::new(token), filename).await {
        eprintln!("Could not set avatar from {filename}: {err}");
        return ExitCode::FAILURE;
    }
    println!("Discord accepted {filename} as the bot avatar.");
    ExitCode::SUCCESS
}

#[test]
fn gif_uri_checks_header_and_encodes_data() {
    assert_eq!(
        gif_uri(b"GIF89a").unwrap(),
        "data:image/gif;base64,R0lGODlh"
    );
    assert_eq!(
        gif_uri(b"GIF87a").unwrap(),
        "data:image/gif;base64,R0lGODdh"
    );
    assert!(gif_uri(b"not a GIF").is_err());
}
