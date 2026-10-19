//! Port of `J/game/domain/bot/SummonRelevance.java`.
//!
//! Whether a summon has anything to do on the field right now.
//!
//! The value scorer prices a summon the same whether or not its unit can act. Measured on the
//! Skies deck, it summoned `wind_spirit`, which only dives at flying units, eleven times a game,
//! and `wind_totem` seven times, 72 of 76 times with nothing coming. Each such cast is mana that
//! does nothing. By [`CardRole`]:
//!
//! - [`CardRole::AntiAir`]: only with an enemy flying unit on the field.
//! - [`CardRole::Defense`] and [`CardRole::Pusher`]: only with an enemy unit on our half of the
//!   field, since they never move and wait for enemies to come to them.
//! - [`CardRole::Support`]: only with at least [`SUPPORT_MIN_ALLIES`] of our units on the field to
//!   support.
//! - Fighters, economy, and summons with no role always count.

use crate::game::domain::bot::bot_magic::BotMagic;
use crate::game::domain::bot::bot_side_util;
use crate::game::domain::bot::bot_visible_object::BotVisibleObject;
use crate::game::domain::bot::card_role::CardRole;
use crate::game::domain::bot::think_context::ThinkContext;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::domain::parameters::Parameters;
use crate::game::service::bot::tag_catalog;

pub const SUPPORT_MIN_ALLIES: usize = 2;

pub fn relevant(magic: &dyn BotMagic, context: &ThinkContext<'_>, parameters: &Parameters) -> bool {
    let Some(role) = CardRole::of(magic) else {
        return true;
    };
    match role {
        CardRole::AntiAir => context
            .objects
            .iter()
            .any(|object| is_enemy_unit(object, context) && flies(object.r#type, parameters)),
        CardRole::Defense | CardRole::Pusher => {
            let half = context
                .player_pos
                .distance(bot_side_util::get_player_position(context.enemy_side))
                / 2.0;
            context.objects.iter().any(|object| {
                is_enemy_unit(object, context)
                    && object.position.distance(context.player_pos) <= half
            })
        }
        CardRole::Support => {
            context
                .objects
                .iter()
                .filter(|object| object.master == context.bot_side)
                .filter(|object| object.targetable)
                .filter(|object| object.r#type != PrefabType::Player)
                .count()
                >= SUPPORT_MIN_ALLIES
        }
        CardRole::Fighter | CardRole::Economy => true,
    }
}

fn is_enemy_unit(object: &BotVisibleObject, context: &ThinkContext<'_>) -> bool {
    object.master == context.enemy_side
        && object.mob
        && object.targetable
        && object.r#type != PrefabType::Player
}

fn flies(prefab_type: PrefabType, parameters: &Parameters) -> bool {
    parameters.get_value_or_default(
        tag_catalog::to_game_object_name(prefab_type),
        ParameterKey::SpawnHeight,
        0.0,
    ) > 0.0
}
