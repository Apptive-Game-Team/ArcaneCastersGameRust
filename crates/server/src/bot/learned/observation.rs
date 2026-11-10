use ac_sim::game::{
    domain::object::vector3::Vector3,
    dto::Master,
    service::{cast_placement, game_context::GameContext},
    util::snapshot_mapper,
};
use serde_json::{Value, json};

/// 모델의 내부 이름 순서로 현재 DB ID와 합법 격자를 만듭니다.
pub fn observe(
    ctx: &GameContext,
    side: Master,
    names: &[String],
) -> Result<(Value, Value), &'static str> {
    let session = ctx.get_session_object().ok_or("session missing")?;
    let parser = ctx.get_magic_parser().ok_or("parser missing")?;
    let all = parser.get_all_magics();
    let mut magics = Vec::new();
    for name in names {
        let found: Vec<_> = all.iter().filter(|magic| magic.name == *name).collect();
        if found.len() != 1 {
            return Err("missing or ambiguous magic name");
        }
        magics.push(found[0].clone());
    }
    let left = side == Master::LeftPlayer;
    if !matches!(side, Master::LeftPlayer | Master::RightPlayer) {
        return Err("invalid side");
    }
    let map = match session.get_map().name() {
        "GRASSLAND" => "Grassland",
        "RIVER" => "River",
        _ => return Err("unsupported map"),
    };
    let data = ctx.get_game_session_data();
    let (own, enemy_hp) = if left {
        (
            data.left_player_data.borrow().clone(),
            data.right_player_data.borrow().hp,
        )
    } else {
        (
            data.right_player_data.borrow().clone(),
            data.left_player_data.borrow().hp,
        )
    };
    if own
        .cards
        .iter()
        .any(|id| !magics.iter().any(|magic| magic.id == *id))
    {
        return Err("unsupported hand");
    }
    let origin = ctx
        .find_player_game_object(side)
        .ok_or("player missing")?
        .get_position();
    let params = ctx.get_parameters();
    let ended = ctx.get_result_checker().check_result();
    let mut mask = vec![true];
    let mut candidates = Vec::new();
    for magic in &magics {
        let cost = params.get_value(magic.name.as_str(), "mana_cost") as i32;
        let range = params.get_value(magic.name.as_str(), "range");
        let usable = !ended && own.valid_card_use(magic.id, cost);
        for slot in 0..180 {
            let x = (slot / 10) as f32 * 18. / 17.;
            let z = (slot % 10) as f32 * 10. / 9.;
            let point = Vector3::new(if left { x } else { 18. - x }, 0., z);
            mask.push(
                usable
                    && origin.distance(point) <= range
                    && !cast_placement::is_blocked(ctx, magic, point),
            );
            candidates.push(json!({"magic_id":magic.id,"slot":slot,"x":point.x,"z":point.z}));
        }
    }
    let objects: Vec<_> = ctx
        .get_game_objects()
        .iter()
        .map(|object| snapshot_mapper::to_dto(object))
        .collect();
    let terrain: Vec<Vec<_>> = (0..18)
        .map(|x| (0..10).map(|z| ctx.get_terrain().is_water(x, z)).collect())
        .collect();
    let timer = ctx.get_game_timer();
    let duration = timer.get_duration() as f64 / 1000.;
    let elapsed = (timer.get_duration() - timer.get_remaining_time_millis()) as f64 / 1000.;
    let side_name = if left { "left" } else { "right" };
    let ids: Vec<_> = magics.iter().map(|magic| magic.id).collect();
    let catalog: Vec<_> = magics
        .iter()
        .map(|magic| json!({"id":magic.id,"name":magic.name}))
        .collect();
    Ok((
        json!({"observation_schema":"public-grid-v7","frame":ctx.get_frame_num(),"grid_shape":[18,10],
        "magic_ids":ids,"objects":objects,"terrain":terrain,"candidates":candidates,"mask":mask,
        "policy_state":{"own":{"hp":own.hp,"mana":own.mana,"max_mana":params.get_value("player","max_mana"),"cards":own.cards},
          "public":{"initial_hp":params.get_value("player","hp"),"opponent_hp":enemy_hp,"elapsed_seconds":elapsed,
            "duration_seconds":duration,"map":map,"side":side_name}},
        "scenario":{"side":side_name,"map":map},"terminated":ended,"truncated":false}),
        json!(catalog),
    ))
}
