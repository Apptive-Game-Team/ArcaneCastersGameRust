//! Port of `J/game/domain/magic/implement/shoot/VineFanMagic.java`.

use super::vine_toss_magic::VineTossMagic;
use crate::game::domain::magic::magic::{BoundMagic, Magic};
use crate::game::domain::object::component::mob::statemachine::attacker::vine_witch_mob::VineFan;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

const FAN_ANGLE_DEGREES: f64 = 60.0;
const SHOT_COUNT: i32 = 3;

/// Casts three vine tosses spread over a 60 degree fan around the aim. `VineWitchMob` casts it
/// through the [`VineFan`] trait.
#[derive(Debug, Default)]
pub struct VineFanMagic {
    vine_toss_magic: VineTossMagic,
}

impl VineFanMagic {
    pub fn new(vine_toss_magic: VineTossMagic) -> Self {
        Self { vine_toss_magic }
    }

    fn resolve_fan_angle_degrees(index: i32) -> f64 {
        if SHOT_COUNT <= 1 {
            return 0.0;
        }
        let angle_step = FAN_ANGLE_DEGREES / f64::from(SHOT_COUNT - 1);
        -FAN_ANGLE_DEGREES / 2.0 + angle_step * f64::from(index)
    }

    fn rotate_on_ground_plane(direction: Vector3, degrees: f64) -> Vector3 {
        let radians = degrees.to_radians();
        let cos = radians.cos();
        let sin = radians.sin();
        Vector3::new(
            (f64::from(direction.get_x()) * cos - f64::from(direction.get_z()) * sin) as f32,
            direction.get_y(),
            (f64::from(direction.get_x()) * sin + f64::from(direction.get_z()) * cos) as f32,
        )
        .normalize()
    }
}

impl Magic for VineFanMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        let cast_origin = game_context
            .find_player_game_object(master)
            .map(|game_object| game_object.get_position());
        self.run_with_origin(game_context, master, cast_origin, position);
    }

    fn is_vine_fan(&self) -> bool {
        true
    }

    fn run_with_origin(
        &self,
        game_context: &GameContext,
        master: Master,
        cast_origin: Option<Vector3>,
        target_position: Vector3,
    ) {
        let Some(cast_origin) = cast_origin else {
            return;
        };

        let center_direction = target_position.subtract(cast_origin).normalize();
        if center_direction == Vector3::ZERO {
            return;
        }

        for i in 0..SHOT_COUNT {
            let angle_degrees = Self::resolve_fan_angle_degrees(i);
            let direction = Self::rotate_on_ground_plane(center_direction, angle_degrees);
            self.vine_toss_magic.run_with_origin(
                game_context,
                master,
                Some(cast_origin),
                cast_origin.plus(direction),
            );
        }
    }
}

impl VineFan for VineFanMagic {
    fn run(
        &self,
        context: &GameContext,
        master: Master,
        cast_origin: Vector3,
        target_position: Vector3,
    ) {
        self.run_with_origin(context, master, Some(cast_origin), target_position);
    }
}

/// `VineWitchMob` holds the parsed bean, which is the bound magic here. Only a bound
/// `VineFanMagic` is handed out as a [`VineFan`] (`BossMagicParser::parse_vine_fan`).
impl VineFan for BoundMagic {
    fn run(
        &self,
        context: &GameContext,
        master: Master,
        cast_origin: Vector3,
        target_position: Vector3,
    ) {
        self.run_with_origin(context, master, Some(cast_origin), target_position);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::context_with_parameters;
    use std::rc::Rc;

    /// The production vine_toss rows: the line each fan blade lays reads them.
    fn vine_toss_context() -> Rc<GameContext> {
        context_with_parameters(&[
            ("vine_toss", "vine_count", 9.0),
            ("vine_toss", "vine_spacing", 1.0),
            ("vine_toss", "vine_spawn_interval", 0.12),
        ])
    }

    #[test]
    fn fans_three_vines_over_sixty_degrees_around_the_aim() {
        let context = vine_toss_context();

        VineFanMagic::default().run_with_origin(
            &context,
            Master::LeftPlayer,
            Some(Vector3::ZERO),
            Vector3::new(10.0, 0.0, 0.0),
        );

        let vines = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(vines.len(), 3);
        // one vine spacing from the origin, rotated -30, 0 and +30 degrees on the ground plane
        let expected = [-30.0_f64, 0.0, 30.0].map(|degrees| {
            let radians = degrees.to_radians();
            (radians.cos() as f32, radians.sin() as f32)
        });
        for (vine, (x, z)) in vines.iter().zip(expected) {
            let position = vine.get_position();
            assert!((position.x - x).abs() < 1e-5, "{position:?}");
            assert!((position.z - z).abs() < 1e-5, "{position:?}");
            assert_eq!(position.y, 0.0);
        }
    }

    #[test]
    fn casts_nothing_when_aimed_at_the_origin_itself() {
        let context = vine_toss_context();

        VineFanMagic::default().run_with_origin(
            &context,
            Master::LeftPlayer,
            Some(Vector3::ZERO),
            Vector3::ZERO,
        );

        assert!(
            context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
                .is_empty()
        );
    }

    #[test]
    fn can_be_cast_by_the_vine_witch_through_the_vine_fan_trait() {
        let context = vine_toss_context();
        let vine_fan: &dyn VineFan = &VineFanMagic::default();

        vine_fan.run(
            &context,
            Master::RightPlayer,
            Vector3::ZERO,
            Vector3::new(0.0, 0.0, 5.0),
        );

        assert_eq!(
            context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
                .len(),
            3
        );
    }
}
