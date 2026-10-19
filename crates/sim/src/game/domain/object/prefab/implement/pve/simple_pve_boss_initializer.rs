//! Port of `J/game/domain/object/prefab/implement/pve/SimplePveBossInitializer.java`.
//!
//! Java's abstract class becomes one struct whose fields are what a subclass passes to `super(...)`;
//! each subclass bean is that struct built by a constructor function (`pve_vine_witch_prefab_
//! initializer::new`). The one override, `createBossMob` of `PveVineWitchPrefabInitializer`, is the
//! [`BossKind`] field.
//!
//! # Magic lookup
//!
//! Java autowires `DatabaseMagicParser` and calls `parseMagicForBot(name)`. `GameContext` has no
//! typed getter for a by-name parse, and the boss mobs take the narrow traits [`BossMagic`] and
//! [`VineFan`] instead of `Magic`, so the session wiring inserts a [`BossMagicParserService`] into
//! the context (`context.insert_service(Rc::new(...))`). Without one no magic resolves and a boss
//! built from a magic list gets an empty one.

use std::rc::Rc;
use std::sync::Arc;

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::magic::magic::BoundMagic;
use crate::game::domain::magic::parser::database_magic_parser::DatabaseMagicParser;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::magic::spawner::Spawner;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::pve_boss_mob::{
    BossMagic, PVEBossMob,
};
use crate::game::domain::object::component::mob::statemachine::attacker::vine_witch_mob::{
    VineFan, VineWitchMob,
};
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

const DEFAULT_BOSS_SPEED: f32 = 0.0;
const DEFAULT_BOSS_ATTACK_INTERVAL: f32 = 2.5;
const DEFAULT_BOSS_ATTACK_RANGE: f32 = 7.0;

/// `DatabaseMagicParser.parseMagicForBot(name)`, as the boss prefabs use it.
pub trait BossMagicParser {
    /// The magic behind bean `magic_name`, or `None` when there is none.
    fn parse_boss_magic(&self, magic_name: &str) -> Option<Rc<dyn BossMagic>>;

    /// `parseMagicForBot(magic_name) instanceof VineFanMagic`: the magic when it is one.
    fn parse_vine_fan(&self, magic_name: &str) -> Option<Rc<dyn VineFan>>;
}

/// The session service that carries the [`BossMagicParser`]; look it up with
/// `context.service::<BossMagicParserService>()`.
pub struct BossMagicParserService {
    pub parser: Box<dyn BossMagicParser>,
}

/// The production [`BossMagicParser`]: `DatabaseMagicParser.parseMagicForBot(name)`.
pub struct DatabaseBossMagicParser {
    parser: Arc<DatabaseMagicParser>,
}

impl DatabaseBossMagicParser {
    pub fn new(parser: Arc<DatabaseMagicParser>) -> Self {
        Self { parser }
    }
}

impl BossMagicParser for DatabaseBossMagicParser {
    fn parse_boss_magic(&self, magic_name: &str) -> Option<Rc<dyn BossMagic>> {
        let magic = self.parser.parse_magic_for_bot_by_name(magic_name)?;
        Some(Rc::new(BoundMagic::clone(&magic)))
    }

    fn parse_vine_fan(&self, magic_name: &str) -> Option<Rc<dyn VineFan>> {
        let magic = self.parser.parse_magic_for_bot_by_name(magic_name)?;
        if !magic.implementation().is_vine_fan() {
            return None;
        }
        Some(Rc::new(BoundMagic::clone(&magic)))
    }
}

/// `record SpawnConfig(PrefabType prefabType, float intervalSec, int spawnCount)`.
#[derive(Debug, Clone, Copy)]
pub struct SpawnConfig {
    pub prefab_type: PrefabType,
    pub interval_sec: f32,
    pub spawn_count: i32,
}

/// Which `createBossMob` the initializer uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossKind {
    /// The base `createBossMob`: a `PVEBossMob`.
    Plain,
    /// `PveVineWitchPrefabInitializer.createBossMob`: a `VineWitchMob` with the `vinefan` magic.
    VineWitch,
}

#[derive(Debug)]
pub struct SimplePveBossInitializer {
    prefab_type: PrefabType,
    parameter_key: &'static str,
    element_type: ElementType,
    boss_speed: f32,
    boss_attack_interval: f32,
    boss_attack_range: f32,
    target_mask: i32,
    spawn_configs: Vec<SpawnConfig>,
    magic_names: Vec<&'static str>,
    boss_kind: BossKind,
}

impl SimplePveBossInitializer {
    /// The constructor that takes the defaults for speed, attack interval and attack range.
    pub fn new(
        prefab_type: PrefabType,
        parameter_key: &'static str,
        element_type: ElementType,
        spawn_configs: Vec<SpawnConfig>,
        magic_names: Vec<&'static str>,
    ) -> Self {
        Self::with_attack(
            prefab_type,
            parameter_key,
            element_type,
            DEFAULT_BOSS_SPEED,
            DEFAULT_BOSS_ATTACK_INTERVAL,
            DEFAULT_BOSS_ATTACK_RANGE,
            spawn_configs,
            magic_names,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_attack(
        prefab_type: PrefabType,
        parameter_key: &'static str,
        element_type: ElementType,
        boss_speed: f32,
        boss_attack_interval: f32,
        boss_attack_range: f32,
        spawn_configs: Vec<SpawnConfig>,
        magic_names: Vec<&'static str>,
    ) -> Self {
        Self {
            prefab_type,
            parameter_key,
            element_type,
            boss_speed,
            boss_attack_interval,
            boss_attack_range,
            target_mask: TargetMask::Ground.bit(),
            spawn_configs,
            magic_names,
            boss_kind: BossKind::Plain,
        }
    }

    /// Replaces `createBossMob` with the given kind.
    pub fn with_boss_kind(mut self, boss_kind: BossKind) -> Self {
        self.boss_kind = boss_kind;
        self
    }

    pub fn boss_speed(&self) -> f32 {
        self.boss_speed
    }

    pub fn boss_attack_interval(&self) -> f32 {
        self.boss_attack_interval
    }

    pub fn boss_attack_range(&self) -> f32 {
        self.boss_attack_range
    }

    pub fn target_mask(&self) -> i32 {
        self.target_mask
    }

    fn create_boss_mob(
        &self,
        game_object: &GameObjectRef,
        max_hp: i32,
        magics: Vec<Rc<dyn BossMagic>>,
    ) -> Rc<dyn crate::game::domain::object::component::Component> {
        match self.boss_kind {
            BossKind::Plain => PVEBossMob::new(
                game_object,
                max_hp,
                self.boss_speed,
                self.target_mask,
                self.boss_attack_interval,
                self.boss_attack_range,
                magics,
            ),
            BossKind::VineWitch => {
                let vine_fan_magic = game_object
                    .get_game_context()
                    .service::<BossMagicParserService>()
                    .and_then(|service| service.parser.parse_vine_fan("vine_fan"));
                VineWitchMob::new(
                    game_object,
                    max_hp,
                    self.boss_speed,
                    self.target_mask,
                    self.boss_attack_interval,
                    self.boss_attack_range,
                    magics,
                    vine_fan_magic,
                )
            }
        }
    }

    fn resolve_magics(&self, game_object: &GameObjectRef) -> Vec<Rc<dyn BossMagic>> {
        let Some(service) = game_object
            .get_game_context()
            .service::<BossMagicParserService>()
        else {
            return Vec::new();
        };
        self.magic_names
            .iter()
            .filter_map(|name| service.parser.parse_boss_magic(name))
            .collect()
    }

    fn select_random_spawn_config(&self, game_object: &GameObjectRef) -> Option<SpawnConfig> {
        if self.spawn_configs.is_empty() {
            return None;
        }
        let random_index = game_object
            .get_game_context()
            .rng()
            .next_int_bound(self.spawn_configs.len() as i32);
        Some(self.spawn_configs[random_index as usize])
    }
}

impl PrefabInitializer for SimplePveBossInitializer {
    fn prefab_type(&self) -> PrefabType {
        self.prefab_type
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters();
        game_object.add_component(RigidBody::new(
            game_object,
            parameters.get_value(self.parameter_key, "mass") as i32,
        ));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            parameters.get_value(self.parameter_key, "radius") as f32,
            true,
        ));
        game_object.set_element(self.element_type);
        // Only objects with a Collidable component take part in collisions. Units and
        // buildings get one through their effect receiver; without it a boss was skipped by
        // PhysicSystem, so projectiles such as the dragon tower's flame flew straight through
        // it and burn, slow and other effects never landed.
        game_object.add_component(CommonEffectReceiver::new(game_object));

        // The boss mob goes on before the Spawner: a Spawner is also a Mob, and damage, slows and
        // every other effect find their target with getComponent(Mob.class), which returns the
        // first one. With the Spawner first, all damage landed on it and was discarded.
        let max_hp = parameters.get_value(self.parameter_key, "hp") as i32;
        let magics = self.resolve_magics(game_object);
        game_object.add_component(self.create_boss_mob(game_object, max_hp, magics));

        if let Some(spawn_config) = self.select_random_spawn_config(game_object) {
            game_object.add_component(Spawner::with_options(
                game_object,
                0,
                spawn_config.prefab_type,
                spawn_config.interval_sec,
                false,
                spawn_config.spawn_count,
            ));
        }
    }
}
