use std::sync::Arc;

use twilight_model::application::interaction::{Interaction, InteractionData, InteractionType};
use twilight_model::id::{Id, marker::RoleMarker};
use twilight_util::builder::interaction_response::AutocompleteBuilder;

use super::{
    autocomplete::handle::handle_autocomplete, commands::handle::handle_command,
    components::handle::handle_component, context::Ctx,
};
use crate::{client::bot::StarboardBot, errors::StarboardResult};

fn command_allowed(name: &str, roles: &[Id<RoleMarker>], managers: &[Id<RoleMarker>]) -> bool {
    name != "starboards" || roles.iter().any(|role| managers.contains(role))
}

pub async fn handle_interaction(
    interaction: Interaction,
    bot: Arc<StarboardBot>,
) -> StarboardResult<()> {
    let Some(data) = &interaction.data else {
        return Ok(());
    };

    match data {
        InteractionData::ApplicationCommand(data) => {
            let data = *data.clone();
            let mut ctx = Ctx::new(bot, interaction, data);
            let roles = ctx
                .interaction
                .member
                .as_ref()
                .map(|member| member.roles.as_slice())
                .unwrap_or_default();
            if !command_allowed(
                &ctx.data.name,
                roles,
                &ctx.bot.config.starboard_manager_role_ids,
            ) {
                if ctx.interaction.kind == InteractionType::ApplicationCommandAutocomplete {
                    let client = ctx.bot.interaction_client().await;
                    let response = AutocompleteBuilder::new(vec![]).build();
                    client
                        .create_response(ctx.interaction.id, &ctx.interaction.token, &response)
                        .await?;
                } else {
                    ctx.respond_str(
                        "You need a starboard manager role to use this command.",
                        true,
                    )
                    .await?;
                }
                return Ok(());
            }

            match ctx.interaction.kind {
                InteractionType::ApplicationCommandAutocomplete => handle_autocomplete(ctx).await?,
                InteractionType::ApplicationCommand => handle_command(ctx).await?,
                _ => (),
            }
        }
        InteractionData::MessageComponent(data) => {
            let data = data.to_owned();
            let ctx = Ctx::new(bot, interaction, data);

            handle_component(ctx).await?;
        }
        _ => {}
    }

    Ok(())
}

#[test]
fn only_starboards_requires_a_matching_role() {
    let managers = [Id::new(1), Id::new(2)];
    assert!(command_allowed(
        "starboards",
        &[Id::new(3), Id::new(2)],
        &managers
    ));
    assert!(!command_allowed("starboards", &[Id::new(3)], &managers));
    assert!(!command_allowed("starboards", &[], &managers));
    assert!(!command_allowed("starboards", &managers, &[]));
    assert!(command_allowed("ping", &[], &[]));
}
