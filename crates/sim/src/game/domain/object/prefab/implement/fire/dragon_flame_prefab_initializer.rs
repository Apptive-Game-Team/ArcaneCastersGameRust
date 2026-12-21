//! Port of `J/game/domain/object/prefab/implement/fire/DragonFlamePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::flame_launcher::FlameLauncher;
use crate::game::domain::object::component::magic::shot::{Shot, ShotConfig};
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::effect::Effect;

use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

/// The projectile a dragon_tower launches. Built like fire_shot, which is the same kind of object:
/// a trigger collider carrying a `Shot`, which flies the direction it is given, explodes on the
/// first enemy it touches, and is destroyed by the field bounds when it touches nothing.
///
/// It burns what it hits, the same as fire_shot.
#[derive(Debug, Default)]
pub struct DragonFlamePrefabInitializer;

impl PrefabInitializer for DragonFlamePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::DragonFlame
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let shoot_parameters = context.get_parameters().object(GameObjectKey::DragonFlame);
        // 불길은 입 높이에서 보이고 지상 공격 판정은 기존 높이를 따른다.
        game_object.add_collider(CircleCollider::with_offset(
            game_object,
            shoot_parameters.float_value(ParameterKey::Radius),
            true,
            Vector3::new(0.0, -FlameLauncher::MUZZLE_HEIGHT, 0.0),
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Burn));
        game_object.add_component_immediately(Shot::new(
            game_object,
            ShotConfig {
                damage: shoot_parameters.int_value(ParameterKey::Damage),
                speed: shoot_parameters.float_value(ParameterKey::Speed),
                range: shoot_parameters.shot_range(),
            },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
    use crate::game::domain::object::component::magic::shot::Shot;
    use crate::game::domain::object::prefab::implement::fire::test_support::{
        context_with, detached,
    };
    use crate::game::domain::parameters::MapParameterSource;
    use crate::game::dto::effect::Effect;

    fn initialized_dragon_flame(
        position: Vector3,
    ) -> (
        std::rc::Rc<crate::game::service::game_context::GameContext>,
        GameObjectRef,
    ) {
        let source = MapParameterSource::new()
            .with("dragon_flame", "radius", 0.3)
            .with("dragon_flame", "damage", 30.0)
            .with("dragon_flame", "speed", 8.0);
        let context = context_with(source);
        let dragon_flame = detached(&context, PrefabType::DragonFlame, position);
        DragonFlamePrefabInitializer.initialize(&dragon_flame);
        (context, dragon_flame)
    }

    #[test]
    fn advertises_dragon_flame_prefab_type() {
        assert_eq!(
            DragonFlamePrefabInitializer.prefab_type(),
            PrefabType::DragonFlame
        );
    }

    #[test]
    fn builds_a_burning_fire_shot_that_carries_the_flames_own_damage_and_speed() {
        let (_context, dragon_flame) = initialized_dragon_flame(Vector3::ZERO);

        assert!(dragon_flame.get_element().has(ElementType::Fire));

        // a trigger, not a body: the flame passes through rather than pushing what it hits
        let collider = dragon_flame.get_first_circle_collider().expect("collider");
        assert_eq!(collider.as_circle().expect("circle").get_radius(), 0.3);
        assert!(collider.is_trigger());

        let shot = dragon_flame.get_component::<Shot>().expect("shot");
        assert_eq!(shot.damage, 30);
        assert_eq!(shot.speed, 8.0);

        let effect_provider = dragon_flame
            .get_component::<EffectProvider>()
            .expect("effect provider");
        assert_eq!(effect_provider.get_effect(), Effect::Burn);
    }

    // Shot itself has no despawn rule; GameObject.setPosition destroys anything it moves past the
    // field bounds. dragon_flame leans on that, because unlike fire_shot it is always fired with
    // no target and reaches the edge whenever its row is empty.
    #[test]
    fn is_destroyed_when_it_flies_off_the_field() {
        use crate::game::domain::object::component::component::Component;

        let (context, dragon_flame) = initialized_dragon_flame(Vector3::new(4.0, 0.0, 5.0));
        context.set_delta_time(1.0);
        let shot = dragon_flame.get_component::<Shot>().expect("shot");
        shot.set_target(Vector3::new(18.0, 0.0, 5.0));

        shot.update();
        assert_eq!(dragon_flame.get_position().x, 12.0);
        assert!(!dragon_flame.is_destroyed());

        shot.update();
        assert!(dragon_flame.is_destroyed());
    }
}
