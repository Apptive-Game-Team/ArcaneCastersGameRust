//! Port of `J/game/domain/object/component/magic/Rune.java`.

use std::rc::Rc;

use super::mob_damageables;
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

pub struct Rune {
    base: ComponentBase,
}

impl Rune {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
        })
    }

    fn explode(&self) {
        let game_object = self.game_object();
        let context = self.game_context();
        let (radius, damage) = {
            let rune_parameters = context.get_parameters().object(GameObjectKey::Rune);
            (
                rune_parameters.float_value(ParameterKey::AttackRange),
                rune_parameters.int_value(ParameterKey::Damage),
            )
        };
        projection::create_projection_from_object_with_width(
            &context,
            &game_object,
            game_object.get_position(),
            &format!("{}Burst", game_object.get_type().name()),
            0.42,
            radius * 2.0,
        );
        let attack_info = AttackInfo::with_elements(damage, game_object.element_total())
            .with_attacker(&game_object);
        for target in context
            .get_physics()
            .overlap_sphere_all_of(&game_object, radius)
        {
            if let Some(mob) = mob_damageables(&target).into_iter().next() {
                mob.on_damaged(attack_info.clone());
            }
        }
    }
}

impl Collidable for Rune {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {
        self.explode();
        self.game_object().destroy();
    }
}

impl Component for Rune {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Collidable);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, context_with_parameters, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;

    #[test]
    fn damages_every_mob_in_range_once_and_disappears() {
        let context =
            context_with_parameters(&[("rune", "attack_range", 2.0), ("rune", "damage", 7.0)]);
        let rune_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireRune,
            Vector3::ZERO,
        );
        let rune = Rune::new(&rune_object);
        let mob_object = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        let mob = DummyMob::new(&mob_object, 20);
        mob_object.add_component_immediately(mob.clone());
        let wall = detached(&context, Master::None, PrefabType::Wall, Vector3::RIGHT);
        let physics = Rc::new(FixedPhysics::default());
        physics
            .objects
            .borrow_mut()
            .extend([mob_object.clone(), wall]);
        context.set_physics(physics);

        rune.on_collision_with_enemy(&mob_object);

        assert_eq!(mob.get_hp(), 13);
        assert!(rune_object.is_destroyed());
        let cues = context.drain_events::<ProjectileDto>();
        assert_eq!(cues.len(), 1);
        let cue = &cues[0];
        assert_eq!(cue.r#type, "FireRuneBurst");
        assert_eq!(cue.width, 4.0);
        assert!(
            matches!(&cue.start, ProjectileTarget::Reference(source) if source.id == rune_object.get_id())
        );
        assert!(matches!(&cue.end, ProjectileTarget::Position(position)
                if position.x == 0.0 && position.y == 0.0 && position.z == 0.0));
    }
}
