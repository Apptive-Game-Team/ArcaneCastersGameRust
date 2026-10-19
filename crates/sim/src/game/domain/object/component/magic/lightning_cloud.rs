//! Port of `J/game/domain/object/component/magic/LightningCloud.java`.
//!
//! A storm cloud that strikes the column of field below it a fixed number of times.
//!
//! The strike is a plain overlap check, not a spawned object: nothing about it needs to live
//! between frames, and the client draws the bolt on the cloud's own sprite.

use std::cell::Cell;
use std::rc::Rc;

use crate::game::config::game_config;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::receiver::lightning_summon_effect_receiver::LightningSummonEffectReceiver;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Master, Status};

pub struct LightningCloud {
    base: ComponentBase,
    strike_interval: f32,
    strike_count: i32,
    damage: i32,
    box_size: Vector3,
    timer: Cell<f32>,
    strikes: Cell<i32>,
    last_strike_visual_timer: Cell<f32>,
}

impl LightningCloud {
    // how long the client takes to grow the bolt out of the cloud on one strike
    const STRIKE_VISUAL_DURATION: f32 = 0.3;

    pub fn new(
        game_object: &GameObject,
        strike_interval: f32,
        strike_count: i32,
        damage: i32,
        radius: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            strike_interval,
            strike_count,
            damage,
            box_size: Vector3::new(
                radius * 2.0,
                game_config::DROP_MAGIC_INITIAL_HEIGHT,
                radius * 2.0,
            ),
            timer: Cell::new(0.0),
            strikes: Cell::new(0),
            last_strike_visual_timer: Cell::new(0.0),
        })
    }

    fn strike(&self) {
        if self.strikes.get() >= self.strike_count {
            return;
        }
        // the client draws the bolt on the cloud itself, growing out of its underside
        self.game_object().set_status(Status::Attack);
        self.strike_column_below();
        self.strikes.set(self.strikes.get() + 1);
    }

    fn strike_column_below(&self) {
        let game_object = self.game_object();
        let context = self.game_context();
        let position = game_object.get_position();
        let box_center = Vector3::new(
            position.get_x(),
            self.box_size.get_y() / 2.0,
            position.get_z(),
        );
        let attack_info = AttackInfo::with_elements(self.damage, game_object.element_total())
            .with_attacker(&game_object);
        let targets = context
            .get_physics()
            .overlap_box_all(box_center, self.box_size);
        let owner = game_object.get_master();
        for target in targets {
            if Rc::ptr_eq(&target, &game_object) || target.is_destroyed() {
                continue;
            }
            if owner != Master::None && target.get_master() == owner {
                // the strike charges the caster's own lightning summons instead of damaging them
                LightningSummonEffectReceiver::overcharge(&target);
                continue;
            }
            let damageables = target.get_components::<dyn Damageable>();
            if damageables.is_empty() {
                continue;
            }
            target.set_status(Status::Damaged);
            for damageable in damageables {
                damageable.on_damaged(attack_info.clone());
            }
        }
        GameObject::new(
            Master::None,
            PrefabType::ElectricField,
            position.grounded(),
            &context,
        );
    }
}

impl Component for LightningCloud {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        let game_object = self.game_object();
        if self.strike_count <= 0 {
            game_object.destroy();
            return;
        }
        game_object.draw_box(
            Vector3::new(0.0, self.box_size.get_y() / 2.0, 0.0),
            self.box_size,
            GizmoCategory::AreaOfEffect,
        );
        self.strike();
    }

    fn update(&self) {
        let delta_time = self.game_context().get_delta_time();
        if self.strikes.get() >= self.strike_count {
            // the last bolt is still growing on the client, so the cloud outlives its last strike
            self.last_strike_visual_timer
                .set(self.last_strike_visual_timer.get() + delta_time);
            if self.last_strike_visual_timer.get() >= Self::STRIKE_VISUAL_DURATION {
                self.game_object().destroy();
            }
            return;
        }

        self.timer.set(self.timer.get() + delta_time);
        while self.strikes.get() < self.strike_count && self.timer.get() >= self.strike_interval {
            self.timer.set(self.timer.get() - self.strike_interval);
            self.strike();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiving;
    use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/LightningCloudTest.java
    const CLOUD_POSITION: Vector3 = Vector3::new(4.0, 2.0, 6.0);

    struct Fixture {
        context: Rc<GameContext>,
        physics: Rc<FixedPhysics>,
        cloud_object: GameObjectRef,
        cloud: Rc<LightningCloud>,
        attack_statuses: Rc<Cell<i32>>,
        _subscription: crate::game::util::synchronous_flow_publisher::FlowSubscription,
    }

    fn cloud(strike_interval: f32, strike_count: i32) -> Fixture {
        let context = context();
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let cloud_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::LightningCloud,
            CLOUD_POSITION,
        );
        cloud_object.set_element(ElementType::Lightning);
        let attack_statuses = Rc::new(Cell::new(0));
        let counter = attack_statuses.clone();
        let subscription = cloud_object.subscribe_status_change(move |event| {
            if event.current == Status::Attack {
                counter.set(counter.get() + 1);
            }
        });
        let cloud = LightningCloud::new(&cloud_object, strike_interval, strike_count, 8, 0.5);
        Fixture {
            context,
            physics,
            cloud_object,
            cloud,
            attack_statuses,
            _subscription: subscription,
        }
    }

    #[test]
    fn strikes_immediately_then_twice_at_two_second_intervals() {
        let fixture = cloud(2.0, 3);
        fixture.cloud.start();
        assert_eq!(fixture.attack_statuses.get(), 1);

        fixture.context.set_delta_time(1.9);
        fixture.cloud.update();
        assert_eq!(fixture.attack_statuses.get(), 1);

        fixture.context.set_delta_time(0.1);
        fixture.cloud.update();
        assert_eq!(fixture.attack_statuses.get(), 2);

        fixture.context.set_delta_time(2.0);
        fixture.cloud.update();
        assert_eq!(fixture.attack_statuses.get(), 3);
        // the cloud outlives its last strike so the client can finish growing the bolt
        assert!(!fixture.cloud_object.is_destroyed());

        fixture.context.set_delta_time(0.3);
        fixture.cloud.update();
        assert!(fixture.cloud_object.is_destroyed());
    }

    #[test]
    fn a_cloud_with_no_strikes_is_destroyed_on_start() {
        let fixture = cloud(2.0, 0);

        fixture.cloud.start();

        assert!(fixture.cloud_object.is_destroyed());
    }

    #[test]
    fn creates_neutral_electric_field_under_the_cloud_on_every_strike() {
        let fixture = cloud(2.0, 1);

        fixture.cloud.start();

        let created = fixture
            .context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].get_type(), PrefabType::ElectricField);
        assert_eq!(created[0].get_master(), Master::None);
        assert_eq!(created[0].get_position(), Vector3::new(4.0, 0.0, 6.0));
    }

    #[test]
    fn damages_enemies_in_the_column_below_the_cloud() {
        let fixture = cloud(2.0, 1);
        let enemy = detached(
            &fixture.context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        let damageable = RecordingDamageable::new(&enemy);
        enemy.add_component_immediately(damageable.clone());
        fixture.physics.objects.borrow_mut().push(enemy.clone());

        fixture.cloud.start();

        assert_eq!(enemy.get_status(), Status::Damaged);
        assert_eq!(damageable.hits.borrow().len(), 1);
        assert_eq!(damageable.hits.borrow()[0].0.damage, 8);
        let boxes = fixture.physics.box_queries.borrow();
        assert_eq!(
            boxes[0],
            (Vector3::new(4.0, 5.0, 6.0), Vector3::new(1.0, 10.0, 1.0))
        );
    }

    #[test]
    fn leaves_the_casters_own_objects_alone() {
        let fixture = cloud(2.0, 1);
        let ally = detached(
            &fixture.context,
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        let damageable = RecordingDamageable::new(&ally);
        ally.add_component_immediately(damageable.clone());
        fixture.physics.objects.borrow_mut().push(ally.clone());

        fixture.cloud.start();

        assert!(damageable.hits.borrow().is_empty());
        assert_eq!(ally.get_status(), Status::Initializing);
    }

    fn lightning_summon(context: &GameContext, master: Master) -> GameObjectRef {
        let game_object = detached(context, master, PrefabType::ElectricSlime, Vector3::ZERO);
        game_object.set_element(ElementType::Lightning);
        game_object.add_component(LightningSummonEffectReceiver::new(&game_object));
        game_object.flush_components();
        game_object
    }

    fn overcharge_of(game_object: &GameObject) -> bool {
        game_object
            .get_component::<LightningSummonEffectReceiver>()
            .unwrap()
            .common()
            .get_effect_by_key(StatusEffectKey::OverchargeReceive)
            .is_some()
    }

    #[test]
    fn overcharges_the_casters_own_lightning_summons_in_the_column_below() {
        let fixture = cloud(2.0, 1);
        let own_summon = lightning_summon(&fixture.context, Master::LeftPlayer);
        let enemy_summon = lightning_summon(&fixture.context, Master::RightPlayer);
        fixture
            .physics
            .objects
            .borrow_mut()
            .extend([own_summon.clone(), enemy_summon.clone()]);

        fixture.cloud.start();

        assert!(overcharge_of(&own_summon));
        assert!(!overcharge_of(&enemy_summon));
    }
}
