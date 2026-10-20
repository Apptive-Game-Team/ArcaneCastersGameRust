//! Port of `J/game/service/CardSelectVisualizer.java`.
//!
//! Puts an idle aura of the aimed card's element on the caster, so the opponent can see a cast
//! coming. The element comes from `magics.element` rather than from an element card.
//!
//! A magic whose element is `None` gets no aura, so the aura alone cannot tell the client that a
//! card is selected. `CardSelectedStatusEffect` carries that on its own and goes on the player for
//! every selected card, element or not; the client raises the staff while it is there.
//!
//! The two status effects belong to the effect components. The visualizer reaches them through
//! the [`IdleAuraEffect`] and [`CardSelectedEffect`] traits (each effect lists its trait in
//! `component_interfaces!`) and builds them through a [`CardSelectEffects`] factory the session
//! is configured with; [`StatusCardSelectEffects`] builds the real ones.

use std::rc::Rc;
use std::sync::Arc;

use super::game_context::GameContext;
use super::magic_input_handler::MagicLookup;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::Component;
use crate::game::domain::object::component::effect::statuseffect::card_selected_status_effect::CardSelectedStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::idle_aura_status_effect::IdleAuraStatusEffect;
use crate::game::domain::object::game_object::GameObjectRef;

/// `IdleAuraStatusEffect` as the visualizer uses it.
pub trait IdleAuraEffect {
    fn get_element(&self) -> ElementType;
    fn cancel(&self);
}

/// `CardSelectedStatusEffect` as the visualizer uses it.
pub trait CardSelectedEffect {
    /// One more card is selected.
    fn select(&self);
    /// One selected card went away.
    fn unselect(&self);
    /// Ended, but still in the component list until the loop flushes removals.
    fn is_expired(&self) -> bool;
}

/// `new IdleAuraStatusEffect(player, element)` and `new CardSelectedStatusEffect(player)`.
pub trait CardSelectEffects: Send + Sync {
    fn new_idle_aura(&self, player: &GameObjectRef, element: ElementType) -> Rc<dyn Component>;
    fn new_card_selected(&self, player: &GameObjectRef) -> Rc<dyn Component>;
}

/// [`CardSelectEffects`] over the real `IdleAuraStatusEffect` and `CardSelectedStatusEffect`.
#[derive(Debug, Default, Clone, Copy)]
pub struct StatusCardSelectEffects;

impl CardSelectEffects for StatusCardSelectEffects {
    fn new_idle_aura(&self, player: &GameObjectRef, element: ElementType) -> Rc<dyn Component> {
        IdleAuraStatusEffect::new(player, element)
    }

    fn new_card_selected(&self, player: &GameObjectRef) -> Rc<dyn Component> {
        CardSelectedStatusEffect::new(player)
    }
}

pub struct CardSelectVisualizer {
    magic_parser: Option<Arc<dyn MagicLookup + Send + Sync>>,
    effects: Option<Arc<dyn CardSelectEffects>>,
}

impl std::fmt::Debug for CardSelectVisualizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CardSelectVisualizer")
            .finish_non_exhaustive()
    }
}

impl CardSelectVisualizer {
    /// A session without a parser shows no aura; one without effects shows nothing at all (the
    /// effect components are not built yet).
    pub fn new(
        magic_parser: Option<Arc<dyn MagicLookup + Send + Sync>>,
        effects: Option<Arc<dyn CardSelectEffects>>,
    ) -> Self {
        Self {
            magic_parser,
            effects,
        }
    }

    pub fn select_card(&self, game_context: &GameContext, user_id: i64, magic_id: i64) {
        let player = find_player(game_context, user_id);
        let Some(effects) = &self.effects else {
            return;
        };
        self.select_idle_aura(effects.as_ref(), &player, magic_id);
        match find_card_selected(&player) {
            Some(card_selected) => card_selected.select(),
            None => player.add_component(effects.new_card_selected(&player)),
        }
    }

    pub fn unselect_card(&self, game_context: &GameContext, user_id: i64, magic_id: i64) {
        let player = find_player(game_context, user_id);
        self.unselect_idle_aura(&player, magic_id);
        if let Some(card_selected) = find_card_selected(&player) {
            card_selected.unselect();
        }
    }

    fn select_idle_aura(
        &self,
        effects: &dyn CardSelectEffects,
        player: &GameObjectRef,
        magic_id: i64,
    ) {
        if let Some(element) = self.to_element(magic_id) {
            if has_idle_aura(player, element) {
                return;
            }
            player.add_component(effects.new_idle_aura(player, element));
        }
    }

    fn unselect_idle_aura(&self, player: &GameObjectRef, magic_id: i64) {
        if let Some(element) = self.to_element(magic_id) {
            for effect in find_idle_auras(player) {
                if effect.get_element() == element {
                    effect.cancel();
                }
            }
        }
    }

    /// A magic with no element gets no aura, the way a cast type card used to get none.
    fn to_element(&self, magic_id: i64) -> Option<ElementType> {
        let magic = self.magic_parser.as_ref()?.get_magic(magic_id)?;
        if magic.element == ElementType::None {
            return None;
        }
        Some(magic.element)
    }
}

fn find_player(game_context: &GameContext, user_id: i64) -> GameObjectRef {
    game_context
        .find_player_game_object_by_user(user_id)
        .unwrap_or_else(|| panic!("Player not found: {user_id}"))
}

fn has_idle_aura(player: &GameObjectRef, element: ElementType) -> bool {
    find_idle_auras(player)
        .iter()
        .any(|effect| effect.get_element() == element)
}

fn find_idle_auras(player: &GameObjectRef) -> Vec<Rc<dyn IdleAuraEffect>> {
    let mut auras = player.get_components::<dyn IdleAuraEffect>();
    auras.extend(player.get_components_to_add_of::<dyn IdleAuraEffect>());
    auras
}

// An expired marker stays in the component list until the loop flushes removals at the end of
// the frame, so skip it: selecting a card in the same frame as a cast must build a new one rather
// than count up an effect the player object has already dropped.
fn find_card_selected(player: &GameObjectRef) -> Option<Rc<dyn CardSelectedEffect>> {
    player
        .get_components::<dyn CardSelectedEffect>()
        .into_iter()
        .chain(player.get_components_to_add_of::<dyn CardSelectedEffect>())
        .find(|effect| !effect.is_expired())
}

#[cfg(test)]
mod tests {
    //! Port of `CardSelectVisualizerTest`, against the real effects.

    use super::*;
    use crate::game::domain::magic::magic::{BoundMagic, Magic};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::session_object::test_support::RecordingSink;
    use crate::game::domain::session_object::{SessionConfig, SessionObject};
    use crate::game::dto::{Effect, Master, Status};

    const USER_ID: i64 = 7;
    const ELEMENTLESS_MAGIC_ID: i64 = 1;
    const FIRE_MAGIC_ID: i64 = 2;
    const UNKNOWN_MAGIC_ID: i64 = 99;

    struct Noop;
    impl Magic for Noop {
        fn run(&self, _: &GameContext, _: Master, _: Vector3) {}
    }

    struct Parser;
    impl MagicLookup for Parser {
        fn parse_magic(
            &self,
            _: i64,
            magic_id: i64,
            _: &std::collections::HashSet<i64>,
        ) -> Option<Arc<BoundMagic>> {
            self.get_magic(magic_id)
        }
        fn get_magic(&self, magic_id: i64) -> Option<Arc<BoundMagic>> {
            let element = match magic_id {
                ELEMENTLESS_MAGIC_ID => ElementType::None,
                FIRE_MAGIC_ID => ElementType::Fire,
                10..=16 => ELEMENTS[(magic_id - 10) as usize],
                _ => return None,
            };
            Some(Arc::new(BoundMagic::new(
                magic_id,
                "m",
                element,
                Arc::new(Noop),
            )))
        }
    }

    const ELEMENTS: [ElementType; 7] = [
        ElementType::None,
        ElementType::Fire,
        ElementType::Water,
        ElementType::Nature,
        ElementType::Lightning,
        ElementType::Rock,
        ElementType::Wind,
    ];

    fn setup() -> (Rc<GameContext>, GameObjectRef, CardSelectVisualizer) {
        let context = GameContext::for_test();
        context.init(SessionObject::new(
            SessionConfig::new("s", USER_ID, 8),
            Arc::new(RecordingSink::default()),
        ));
        let player = context.spawn(Master::LeftPlayer, PrefabType::Player, Vector3::ZERO);
        context
            .get_game_session_data()
            .push_game_object(player.clone());
        let visualizer = CardSelectVisualizer::new(
            Some(Arc::new(Parser)),
            Some(Arc::new(StatusCardSelectEffects)),
        );
        (context, player, visualizer)
    }

    #[test]
    fn every_element_marks_the_selection() {
        let (context, player, visualizer) = setup();
        for id in 10..=16 {
            visualizer.select_card(&context, USER_ID, id);
            assert!(player.get_effects().contains(&Effect::CardSelected));

            visualizer.unselect_card(&context, USER_ID, id);
            player.flush_components();
            assert!(!player.get_effects().contains(&Effect::CardSelected));
        }
    }

    #[test]
    fn an_elementless_magic_still_marks_the_selection() {
        let (context, player, visualizer) = setup();
        visualizer.select_card(&context, USER_ID, ELEMENTLESS_MAGIC_ID);
        assert_eq!(player.get_effects(), [Effect::CardSelected]);
    }

    #[test]
    fn an_element_magic_keeps_its_idle_aura() {
        let (context, player, visualizer) = setup();
        visualizer.select_card(&context, USER_ID, FIRE_MAGIC_ID);
        assert!(player.get_effects().contains(&Effect::FireIdleAura));
        assert!(player.get_effects().contains(&Effect::CardSelected));

        visualizer.unselect_card(&context, USER_ID, FIRE_MAGIC_ID);
        assert!(!player.get_effects().contains(&Effect::FireIdleAura));
        assert!(!player.get_effects().contains(&Effect::CardSelected));
    }

    #[test]
    fn the_marker_stays_until_the_last_selected_card_goes() {
        let (context, player, visualizer) = setup();
        visualizer.select_card(&context, USER_ID, FIRE_MAGIC_ID);
        visualizer.select_card(&context, USER_ID, ELEMENTLESS_MAGIC_ID);

        visualizer.unselect_card(&context, USER_ID, FIRE_MAGIC_ID);
        assert!(player.get_effects().contains(&Effect::CardSelected));

        visualizer.unselect_card(&context, USER_ID, ELEMENTLESS_MAGIC_ID);
        assert!(!player.get_effects().contains(&Effect::CardSelected));
    }

    #[test]
    fn a_successful_cast_clears_the_marker() {
        let (context, player, visualizer) = setup();
        visualizer.select_card(&context, USER_ID, ELEMENTLESS_MAGIC_ID);
        player.flush_components();

        player.set_status(Status::Attack);

        assert!(!player.get_effects().contains(&Effect::CardSelected));
    }

    #[test]
    fn an_unknown_magic_id_still_marks_the_selection_and_the_rejected_cast_clears_it() {
        let (context, player, visualizer) = setup();
        visualizer.select_card(&context, USER_ID, UNKNOWN_MAGIC_ID);
        assert_eq!(player.get_effects(), [Effect::CardSelected]);
        player.flush_components();

        player.set_status(Status::Hindered);

        assert!(!player.get_effects().contains(&Effect::CardSelected));
    }

    #[test]
    fn a_card_selected_in_the_same_frame_as_a_cast_builds_a_fresh_marker() {
        let (context, player, visualizer) = setup();
        visualizer.select_card(&context, USER_ID, ELEMENTLESS_MAGIC_ID);
        player.flush_components();
        player.set_status(Status::Attack);

        // the expired effect is still in the component list until the loop flushes removals
        visualizer.select_card(&context, USER_ID, ELEMENTLESS_MAGIC_ID);
        assert!(player.get_effects().contains(&Effect::CardSelected));

        visualizer.unselect_card(&context, USER_ID, ELEMENTLESS_MAGIC_ID);
        assert!(!player.get_effects().contains(&Effect::CardSelected));
    }
}
