//! Port of `J/game/domain/object/component/effect/ElectricDeathEnergy.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::statuseffect::overcharge_status_effect::OverchargeStatusEffect;
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::combat_death_listener::CombatDeathListener;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::dto::frame::projectile::position_projectile_target::PositionProjectileTarget;
use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;

const ABSORB_PROJECTILE_TYPE: &str = "ElectricAbsorb";
const ABSORB_PROJECTILE_DURATION: f32 = 0.35;

pub struct ElectricDeathEnergy {
    base: ComponentBase,
    consumed: Cell<bool>,
}

impl ElectricDeathEnergy {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            consumed: Cell::new(false),
        })
    }

    fn find_absorber(&self, death_position: Vector3, radius: f32) -> Option<GameObjectRef> {
        let game_object = self.game_object();
        self.game_context()
            .get_active_game_objects()
            .into_iter()
            .filter(|candidate| !Rc::ptr_eq(candidate, &game_object))
            .filter(|candidate| candidate.is_active())
            .filter(|candidate| candidate.get_master() == game_object.get_master())
            .filter(|candidate| candidate.get_element().native_has(ElementType::Lightning))
            .filter(|candidate| candidate.has_component::<dyn Mob>())
            .filter(|candidate| !candidate.get_components::<dyn Damageable>().is_empty())
            .filter(|candidate| !candidate.get_components::<ElectricDeathEnergy>().is_empty())
            .filter(|candidate| candidate.get_position().distance(death_position) <= radius as f64)
            .min_by(|a, b| {
                a.get_position()
                    .distance(death_position)
                    .total_cmp(&b.get_position().distance(death_position))
            })
    }
}

impl CombatDeathListener for ElectricDeathEnergy {
    fn on_combat_death(&self) {
        if self.consumed.get() {
            return;
        }
        self.consumed.set(true);
        let context = self.game_context();
        let death_position = self.game_object().get_position();
        // 전기 필드 자체는 Mob 이 죽을 때 DeathField 가 원소에 따라 깐다.
        let (radius, duration) = {
            let field_parameters = context
                .get_parameters()
                .object(GameObjectKey::ElectricField);
            (
                field_parameters.float_value(ParameterKey::Radius),
                field_parameters.float_value(ParameterKey::Duration),
            )
        };

        if let Some(absorber) = self.find_absorber(death_position, radius) {
            OverchargeStatusEffect::apply(&absorber, duration);
            context.add_event(ProjectileDto {
                r#type: ABSORB_PROJECTILE_TYPE.to_string(),
                start: ProjectileTarget::Position(PositionProjectileTarget {
                    x: death_position.x,
                    y: death_position.y,
                    z: death_position.z,
                }),
                end: ProjectileTarget::Reference(ReferenceProjectileTarget {
                    id: absorber.get_id(),
                }),
                duration: ABSORB_PROJECTILE_DURATION,
                width: 0.0,
            });
        }
    }
}

impl Component for ElectricDeathEnergy {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(CombatDeathListener);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
    use crate::game::domain::object::component::test_support::{
        TestMob, context_with_parameters, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    // J/.../component/effect/ElectricDeathEnergyTest.java
    #[allow(clippy::too_many_arguments)]
    fn candidate(
        context: &GameContext,
        position: Vector3,
        master: Master,
        lightning: bool,
        damageable: bool,
        active: bool,
        eligible_creature: bool,
    ) -> GameObjectRef {
        let target = detached(context, master, PrefabType::ElectricSlime, position);
        if lightning {
            target.set_element(ElementType::Lightning);
        }
        if active {
            target.set_status(Status::Idle);
        }
        if damageable {
            target.add_component_immediately(TestMob::new(&target, 10, 1.0));
        }
        if eligible_creature {
            target.add_component_immediately(ElectricDeathEnergy::new(&target));
        }
        context
            .get_game_session_data()
            .push_game_object(target.clone());
        target
    }

    fn context_with_field() -> Rc<GameContext> {
        context_with_parameters(&[
            ("electric_field", "radius", 5.0),
            ("electric_field", "duration", 6.0),
        ])
    }

    fn projectiles(context: &GameContext) -> Vec<ProjectileDto> {
        context.drain_events::<ProjectileDto>()
    }

    #[test]
    fn leaves_the_electric_field_to_death_field_without_an_absorber() {
        let context = context_with_field();
        let source = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::ElectricSlime,
            Vector3::new(3.0, 2.0, 4.0),
        );
        ElectricDeathEnergy::new(&source).on_combat_death();
        assert!(
            context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
                .is_empty()
        );
        assert!(projectiles(&context).is_empty());
    }

    #[test]
    fn selects_nearest_eligible_ally_and_emits_position_to_reference_absorption() {
        let context = context_with_field();
        let death_position = Vector3::new(3.0, 0.0, 4.0);
        let source = candidate(
            &context,
            death_position,
            Master::LeftPlayer,
            true,
            true,
            true,
            true,
        );
        let enemy = candidate(
            &context,
            Vector3::new(3.2, 0.0, 4.0),
            Master::RightPlayer,
            true,
            true,
            true,
            true,
        );
        let non_lightning = candidate(
            &context,
            Vector3::new(3.3, 0.0, 4.0),
            Master::LeftPlayer,
            false,
            true,
            true,
            true,
        );
        let dead = candidate(
            &context,
            Vector3::new(3.4, 0.0, 4.0),
            Master::LeftPlayer,
            true,
            true,
            false,
            true,
        );
        let building = candidate(
            &context,
            Vector3::new(3.5, 0.0, 4.0),
            Master::LeftPlayer,
            true,
            true,
            true,
            false,
        );
        let out_of_range = candidate(
            &context,
            Vector3::new(9.0, 0.0, 4.0),
            Master::LeftPlayer,
            true,
            true,
            true,
            true,
        );
        let farther = candidate(
            &context,
            Vector3::new(6.0, 0.0, 4.0),
            Master::LeftPlayer,
            true,
            true,
            true,
            true,
        );
        let nearest = candidate(
            &context,
            Vector3::new(4.0, 0.0, 4.0),
            Master::LeftPlayer,
            true,
            true,
            true,
            true,
        );

        source
            .get_component::<ElectricDeathEnergy>()
            .unwrap()
            .on_combat_death();

        let overcharged = |object: &GameObjectRef| {
            !object
                .get_components_to_add_of::<OverchargeStatusEffect>()
                .is_empty()
        };
        assert!(overcharged(&nearest));
        assert!(!overcharged(&farther));
        for other in [&enemy, &non_lightning, &dead, &building, &out_of_range] {
            assert!(!overcharged(other));
        }
        let events = projectiles(&context);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].r#type, "ElectricAbsorb");
        assert_eq!(events[0].duration, 0.35);
        assert_eq!(
            events[0].start,
            ProjectileTarget::Position(PositionProjectileTarget {
                x: 3.0,
                y: 0.0,
                z: 4.0
            })
        );
        assert_eq!(
            events[0].end,
            ProjectileTarget::Reference(ReferenceProjectileTarget {
                id: nearest.get_id()
            })
        );
    }

    #[test]
    fn handles_repeated_combat_death_only_once() {
        let context = context_with_field();
        let source = candidate(
            &context,
            Vector3::new(3.0, 0.0, 4.0),
            Master::LeftPlayer,
            true,
            true,
            true,
            true,
        );
        let absorber = candidate(
            &context,
            Vector3::new(4.0, 0.0, 4.0),
            Master::LeftPlayer,
            true,
            true,
            true,
            true,
        );
        let energy = source.get_component::<ElectricDeathEnergy>().unwrap();
        energy.on_combat_death();
        energy.on_combat_death();
        // a second application would extend the pending effect instead of adding another one
        let pending = absorber.get_components_to_add_of::<OverchargeStatusEffect>();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].get_remaining(), 6.0);
    }

    #[test]
    fn extends_pending_overcharge_by_the_configured_electric_field_duration() {
        let context = context_with_field();
        let source = candidate(
            &context,
            Vector3::new(3.0, 0.0, 4.0),
            Master::LeftPlayer,
            true,
            true,
            true,
            true,
        );
        let absorber = candidate(
            &context,
            Vector3::new(4.0, 0.0, 4.0),
            Master::LeftPlayer,
            true,
            true,
            true,
            true,
        );
        let pending = OverchargeStatusEffect::new(&absorber, 1.0);
        absorber.add_component(pending.clone());

        source
            .get_component::<ElectricDeathEnergy>()
            .unwrap()
            .on_combat_death();

        assert_eq!(pending.get_remaining(), 7.0);
        assert_eq!(
            absorber
                .get_components_to_add_of::<OverchargeStatusEffect>()
                .len(),
            1
        );
    }
}
