//! Port of `J/game/domain/object/component/mob/DeathField.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::mob::simple::player_health_component::PlayerHealthComponent;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// Marker for the magic track's `Drop` component (`J/game/domain/object/component/magic/Drop.java`),
/// which is a `Mob` that never leaves a death field. `Drop` lists it in `component_interfaces!`.
pub trait DropMarker {}

pub struct DeathField;

/// 순서를 고정해 두어야 같은 원소 조합에서 무작위 선택이 매번 같은 후보 목록을 본다.
/// (The order is fixed so the random pick sees the same candidate list for the same elements.)
const FIELD_ELEMENTS: [ElementType; 4] = [
    ElementType::Fire,
    ElementType::Water,
    ElementType::Nature,
    ElementType::Lightning,
];

fn field_by_element(element: ElementType) -> PrefabType {
    match element {
        ElementType::Fire => PrefabType::FireField,
        ElementType::Water => PrefabType::WaterField,
        ElementType::Nature => PrefabType::LeafField,
        ElementType::Lightning => PrefabType::ElectricField,
        other => panic!("no death field for {other:?}"),
    }
}

impl DeathField {
    pub fn spawn(deceased: &GameObject) {
        let context = deceased.get_game_context();
        if context.suppresses_death_fields() || !Self::leaves_field(deceased) {
            return;
        }

        let candidates: Vec<ElementType> = {
            let element = deceased.get_element();
            FIELD_ELEMENTS
                .iter()
                .copied()
                .filter(|candidate| element.native_has(*candidate))
                .collect()
        };
        if candidates.is_empty() {
            return;
        }

        let index = context.rng().next_int_bound(candidates.len() as i32) as usize;
        let chosen = candidates[index];
        let field_position = deceased.get_position().grounded();
        GameObject::new(
            deceased.get_master(),
            field_by_element(chosen),
            field_position,
            &context,
        );
    }

    /// 떨어지는 마법(Drop)도 Mob 이고 플레이어 본체도 Mob 이지만, 둘 다 유닛이나 건물이 아니다.
    /// (A falling Drop and the player body are Mobs too, but neither is a unit or a building.)
    fn leaves_field(deceased: &GameObject) -> bool {
        !deceased.has_component::<dyn DropMarker>()
            && !deceased.has_component::<PlayerHealthComponent>()
    }
}
