//! Port of `J/game/domain/object/component/magic/ShockTrapDetector.java`.
//!
//! Arms on placement and stays on the field indefinitely: nothing ages it out. It waits for an
//! opponent to enter `radius`, counts down `trigger_delay`, then stuns whoever is still inside the
//! radius at that moment and destroys itself, the same one-shot shape as `Explode`. The only
//! other way it leaves the field is an enemy killing its `DummyMob` hit points.
//!
//! Only enemy units can start the countdown or receive the stun.

use std::cell::Cell;
use std::rc::Rc;

use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::effect_apply_policy::EffectApplyPolicy;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiving;
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::stun_status_effect::StunStatusEffect;
use crate::game::domain::object::component::mob::detector::target_relation::is_unit;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::dto::frame::game_event_dto::GameEventDto;
use crate::game::dto::{Effect, Status};

pub struct ShockTrapDetector {
    base: ComponentBase,
    radius: f32,
    trigger_delay: f32,
    stun_duration: f32,
    counting: Cell<bool>,
    triggered: Cell<bool>,
    trigger_counter: Cell<f32>,
}

impl ShockTrapDetector {
    pub fn new(
        game_object: &GameObject,
        radius: f32,
        trigger_delay: f32,
        stun_duration: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            radius,
            trigger_delay,
            stun_duration,
            counting: Cell::new(false),
            triggered: Cell::new(false),
            trigger_counter: Cell::new(0.0),
        })
    }

    fn trigger(&self) {
        for target in self.detect_enemies() {
            self.stun(&target);
        }
        let game_object = self.game_object();
        game_object.remove_effect(Effect::ShockTrapArming);
        game_object.set_status(Status::Attack);
        self.game_context()
            .add_event(GameEventDto::shock(game_object.get_id()));
        self.triggered.set(true);
        game_object.destroy();
    }

    fn detect_enemies(&self) -> Vec<GameObjectRef> {
        let game_object = self.game_object();
        let opponent = match game_object.get_master() {
            Master::LeftPlayer => Master::RightPlayer,
            Master::RightPlayer => Master::LeftPlayer,
            Master::None => return Vec::new(),
        };
        self.game_context()
            .overlap_sphere_all_of(&game_object, self.radius)
            .into_iter()
            .filter(|target| {
                target.get_master() == opponent
                    && target.is_active()
                    && !target.is_dying()
                    && is_unit(target)
            })
            .collect()
    }

    fn stun(&self, target: &GameObjectRef) {
        let key = StatusEffectKey::TrapStunReceive;
        let duration = self.stun_duration;
        if let Some(receiver) = target.get_component::<dyn CommonEffectReceiving>() {
            receiver.common().apply_effect(
                key,
                || StunStatusEffect::new(target, duration, key, Effect::Shock),
                EffectApplyPolicy::RefreshDuration,
                duration,
            );
            return;
        }
        for effect in target.get_components_to_add_of::<StunStatusEffect>() {
            if effect.get_key() == key {
                effect.refresh(duration);
                return;
            }
        }
        target.add_component(StunStatusEffect::new(target, duration, key, Effect::Shock));
    }
}

impl Component for ShockTrapDetector {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object()
            .draw_circle(Vector3::ZERO, self.radius, GizmoCategory::DetectionRange);
    }

    fn update(&self) {
        if self.triggered.get() {
            return;
        }
        if !self.counting.get() {
            if !self.detect_enemies().is_empty() {
                self.counting.set(true);
                self.trigger_counter.set(0.0);
                self.game_object().add_effect(Effect::ShockTrapArming);
            }
            return;
        }

        self.trigger_counter
            .set(self.trigger_counter.get() + self.game_context().get_delta_time());
        if self.trigger_counter.get() < self.trigger_delay {
            return;
        }
        self.trigger();
    }

    fn on_destroy(&self) {
        self.game_object().remove_effect(Effect::ShockTrapArming);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::mob::simple::player_health_component::PlayerHealthComponent;
    use crate::game::domain::object::component::mob::statemachine::attacker::slime::Slime;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/ShockTrapDetectorTest.java
    const RADIUS: f32 = 3.0;
    const TRIGGER_DELAY: f32 = 2.0;
    const STUN_DURATION: f32 = 1.5;

    struct Fixture {
        context: Rc<GameContext>,
        physics: Rc<FixedPhysics>,
        trap: GameObjectRef,
        enemy: GameObjectRef,
        detector: Rc<ShockTrapDetector>,
    }

    fn set_up(with_receiver: bool) -> Fixture {
        let context = context();
        context.set_delta_time(TRIGGER_DELAY);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let trap = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::ShockTrap,
            Vector3::ZERO,
        );
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        enemy.set_status(Status::Idle);
        enemy.add_component_immediately(Slime::new(&enemy, 100, 1.0, 1, 10, 1.0));
        if with_receiver {
            enemy.add_component_immediately(CommonEffectReceiver::new(&enemy));
        }
        physics.objects.borrow_mut().push(enemy.clone());
        let detector = ShockTrapDetector::new(&trap, RADIUS, TRIGGER_DELAY, STUN_DURATION);
        Fixture {
            context,
            physics,
            trap,
            enemy,
            detector,
        }
    }

    fn stunned(enemy: &GameObject) -> bool {
        enemy
            .get_component::<CommonEffectReceiver>()
            .and_then(|receiver| receiver.get_effect_by_key(StatusEffectKey::TrapStunReceive))
            .is_some()
    }

    fn shock_events(context: &GameContext) -> Vec<GameEventDto> {
        context.drain_events::<GameEventDto>()
    }

    #[test]
    fn stuns_targets_still_in_range_when_trigger_delay_elapses() {
        let fixture = set_up(true);

        fixture.detector.update(); // enemy first seen: countdown starts, does not consume time yet
        assert!(!stunned(&fixture.enemy));
        fixture.detector.update(); // countdown elapses: enemy still in range gets stunned

        assert!(stunned(&fixture.enemy));
    }

    #[test]
    fn does_not_stun_a_target_that_left_before_trigger_delay_elapses() {
        let fixture = set_up(true);
        fixture.detector.update(); // enemy seen: countdown starts
        fixture.physics.objects.borrow_mut().clear(); // enemy left the radius

        fixture.detector.update(); // countdown elapses, but nobody remains inside

        assert!(!stunned(&fixture.enemy));
    }

    #[test]
    fn emits_exactly_one_shock_event_carrying_the_trap_id_when_the_trigger_fires() {
        let fixture = set_up(true);
        fixture.detector.update();
        assert!(shock_events(&fixture.context).is_empty());

        fixture.detector.update();

        assert_eq!(
            shock_events(&fixture.context),
            vec![GameEventDto::shock(fixture.trap.get_id())]
        );
    }

    #[test]
    fn emits_a_shock_event_even_when_the_enemy_left_before_trigger_delay_elapsed() {
        let fixture = set_up(true);
        fixture.detector.update();
        fixture.physics.objects.borrow_mut().clear();

        fixture.detector.update();

        assert!(!stunned(&fixture.enemy));
        assert_eq!(
            shock_events(&fixture.context),
            vec![GameEventDto::shock(fixture.trap.get_id())]
        );
    }

    #[test]
    fn adds_the_arming_effect_when_an_enemy_enters_range_and_removes_it_when_the_trigger_fires() {
        let fixture = set_up(true);

        fixture.detector.update();
        assert!(fixture.trap.has_effect(Effect::ShockTrapArming));

        fixture.detector.update();
        assert!(!fixture.trap.has_effect(Effect::ShockTrapArming));
    }

    #[test]
    fn removes_the_arming_effect_when_the_trap_is_destroyed_mid_countdown() {
        let fixture = set_up(false);
        fixture.detector.update();
        assert!(fixture.trap.has_effect(Effect::ShockTrapArming));

        fixture.detector.on_destroy();

        assert!(!fixture.trap.has_effect(Effect::ShockTrapArming));
    }

    #[test]
    fn destroys_itself_when_the_trigger_fires_and_does_not_stun_a_second_time() {
        let fixture = set_up(true);
        fixture.detector.update();
        fixture.detector.update();
        assert!(fixture.trap.is_destroyed());
        assert_eq!(shock_events(&fixture.context).len(), 1);

        // the enemy is still sitting in range, but the trap already discharged and must not fire again
        fixture.detector.update();

        assert!(shock_events(&fixture.context).is_empty());
    }

    #[test]
    fn does_not_destroy_itself_before_the_trigger_fires() {
        let fixture = set_up(true);

        fixture.detector.update();

        assert!(!fixture.trap.is_destroyed());
    }

    #[test]
    fn an_enemy_without_a_receiver_gets_a_stun_effect_added_directly() {
        let fixture = set_up(false);
        fixture.detector.update();
        fixture.detector.update();

        assert_eq!(
            fixture
                .enemy
                .get_components_to_add_of::<StunStatusEffect>()
                .len(),
            1
        );
    }

    #[test]
    fn ignores_damageable_projectiles_buildings_and_players_during_detection_and_stun() {
        let fixture = set_up(true);
        let enemy = |kind| detached(&fixture.context, Master::RightPlayer, kind, Vector3::RIGHT);
        let projectile = enemy(PrefabType::FireShot);
        projectile.add_component_immediately(RecordingDamageable::new(&projectile));
        let tower = enemy(PrefabType::GroundTower);
        tower.add_component_immediately(DummyMob::new(&tower, 100));
        let player = enemy(PrefabType::Player);
        player.add_component_immediately(PlayerHealthComponent::new(&player, 100));
        let mut ignored = vec![projectile, tower, player];
        for master in [Master::LeftPlayer, Master::None] {
            let unit = detached(
                &fixture.context,
                master,
                PrefabType::FireSlime,
                Vector3::RIGHT,
            );
            unit.add_component_immediately(Slime::new(&unit, 100, 1.0, 1, 10, 1.0));
            ignored.push(unit);
        }
        for target in &ignored {
            target.set_status(Status::Idle);
        }
        fixture.physics.objects.replace(ignored.clone());
        fixture.detector.update();
        assert!(!fixture.trap.has_effect(Effect::ShockTrapArming));
        fixture
            .physics
            .objects
            .borrow_mut()
            .push(fixture.enemy.clone());
        fixture.detector.update();
        fixture.detector.update();
        assert!(stunned(&fixture.enemy));
        for target in ignored {
            assert!(
                target
                    .get_components_to_add_of::<StunStatusEffect>()
                    .is_empty()
            );
        }
    }

    #[test]
    fn ignores_an_enemy_field_without_hit_points() {
        let context = context();
        context.set_delta_time(TRIGGER_DELAY);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let trap = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::ShockTrap,
            Vector3::ZERO,
        );
        let field = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireField,
            Vector3::RIGHT,
        );
        physics.objects.borrow_mut().push(field.clone());
        let detector = ShockTrapDetector::new(&trap, RADIUS, TRIGGER_DELAY, STUN_DURATION);

        detector.update();
        detector.update();

        assert!(!trap.has_effect(Effect::ShockTrapArming));
        assert!(shock_events(&context).is_empty());
        assert!(!trap.is_destroyed());
    }
}
