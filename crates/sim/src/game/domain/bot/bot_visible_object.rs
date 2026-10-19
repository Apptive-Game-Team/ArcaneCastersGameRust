//! Port of `J/game/domain/bot/BotVisibleObject.java`.

use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

/// Assumed hit points when the object carries no mob component.
pub const UNKNOWN_HP: i32 = 10;

/// Reads the current hit points off an object's `Mob` component, or `None` when it has none.
///
/// The `Mob` skeleton in `ac-sim` has no `get_hp` yet (the mob track adds it with the rest of
/// `Mob.java`), so the bot takes this as an argument. The coordinator passes
/// `|go| go.get_component::<dyn Mob>().map(|mob| mob.get_hp())` once `Mob::get_hp` exists.
pub type MobHpReader<'a> = &'a dyn Fn(&GameObject) -> Option<i32>;

/// One game object as the bot saw it at a single frame. Everything the brain reads off an object
/// is copied in here, position included: the loop thread moves the live object every frame, so
/// holding a reference to it would leak the race this type exists to close.
///
/// `hp` and `targetable` are copied for the same reason: threat assessment used to read the mob
/// component and the status flags from the bot executor thread, while the loop thread could be
/// flushing them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BotVisibleObject {
    pub id: i32,
    pub master: Master,
    pub r#type: PrefabType,
    pub position: Vector3,
    pub hp: i32,
    pub mob: bool,
    pub targetable: bool,
}

impl BotVisibleObject {
    /// Called on the loop thread while nothing else is mutating the object.
    pub fn of(game_object: &GameObject, mob_hp: MobHpReader<'_>) -> Self {
        Self {
            id: game_object.get_id(),
            master: game_object.get_master(),
            r#type: game_object.get_type(),
            position: game_object.get_position(),
            hp: read_hp(game_object, mob_hp),
            mob: game_object.has_component::<dyn Mob>(),
            targetable: game_object.is_active() && !game_object.is_dying(),
        }
    }
}

fn read_hp(game_object: &GameObject, mob_hp: MobHpReader<'_>) -> i32 {
    if !game_object.has_component::<dyn Mob>() {
        return UNKNOWN_HP;
    }
    match mob_hp(game_object) {
        Some(hp) => hp.max(1),
        None => UNKNOWN_HP,
    }
}
