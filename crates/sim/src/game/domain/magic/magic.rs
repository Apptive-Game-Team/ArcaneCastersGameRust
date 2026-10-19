//! Port of `J/game/domain/magic/Magic.java`.
//!
//! Java's `Magic` is a Spring singleton whose `id`, `name` and `element` fields the parser fills
//! in from the `magics` row at startup. The port splits the two halves: [`Magic`] is the
//! stateless behavior a `domain/magic/implement` struct provides and registers under its bean
//! name in the [`MagicRegistry`](super::MagicRegistry), shared by every session; [`BoundMagic`]
//! is that behavior bound to its row, which the parser hands out where Java hands out the bean.

use std::fmt;
use std::sync::Arc;

use super::element_type::ElementType;
use super::object_summoning_magic::ObjectSummoningMagic;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// `abstract class Magic`: what a cast does. Implementations are shared by every session
/// (`Send + Sync`) and keep no per-session state; Java's injected `Parameters` are read from the
/// context instead.
pub trait Magic: Send + Sync + 'static {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3);

    /// `run(gameContext, master, castOrigin, position)`. Java's `castOrigin` may be null.
    fn run_with_origin(
        &self,
        game_context: &GameContext,
        master: Master,
        _cast_origin: Option<Vector3>,
        position: Vector3,
    ) {
        self.run(game_context, master, position);
    }

    /// `this instanceof ObjectSummoningMagic`.
    fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        None
    }

    /// `this instanceof AbstractSpawnMagic`.
    fn is_spawn_magic(&self) -> bool {
        false
    }

    /// `this instanceof AbstractExplosionMagic`.
    fn is_explosion_magic(&self) -> bool {
        false
    }

    /// `this instanceof VineFanMagic`.
    fn is_vine_fan(&self) -> bool {
        false
    }
}

/// A magic bean with the `magics` row it was matched to. `name` equals the bean name, which
/// equals `magics.name`, which is also the `game_objects.name` the cast reads `mana_cost` and
/// `range` under.
#[derive(Clone)]
pub struct BoundMagic {
    pub id: i64,
    pub name: String,
    pub element: ElementType,
    implementation: Arc<dyn Magic>,
}

impl fmt::Debug for BoundMagic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BoundMagic")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("element", &self.element)
            .finish_non_exhaustive()
    }
}

impl BoundMagic {
    pub fn new(
        id: i64,
        name: impl Into<String>,
        element: ElementType,
        implementation: Arc<dyn Magic>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            element,
            implementation,
        }
    }

    pub fn get_id(&self) -> i64 {
        self.id
    }

    pub fn get_name(&self) -> &str {
        &self.name
    }

    pub fn get_element(&self) -> ElementType {
        self.element
    }

    pub fn implementation(&self) -> &Arc<dyn Magic> {
        &self.implementation
    }

    pub fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        self.implementation.run(game_context, master, position);
    }

    pub fn run_with_origin(
        &self,
        game_context: &GameContext,
        master: Master,
        cast_origin: Option<Vector3>,
        position: Vector3,
    ) {
        self.implementation
            .run_with_origin(game_context, master, cast_origin, position);
    }

    /// `magic instanceof ObjectSummoningMagic summoning`.
    pub fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        self.implementation.as_object_summoning()
    }

    /// `magic instanceof AbstractSpawnMagic`.
    pub fn is_spawn_magic(&self) -> bool {
        self.implementation.is_spawn_magic()
    }

    /// `magic instanceof AbstractExplosionMagic`.
    pub fn is_explosion_magic(&self) -> bool {
        self.implementation.is_explosion_magic()
    }
}
