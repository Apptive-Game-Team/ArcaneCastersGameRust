use ac_sim::game::{
    domain::object::vector3::Vector3,
    dto::{Master, frame::snapshot_object_dto::SnapshotObjectDto},
    service::game_context::GameContext,
    util::snapshot_mapper,
};
use serde_json::{Value, json};

struct Observation<'a> {
    ctx: &'a GameContext,
    ids: Vec<i64>,
    specs: Vec<(String, String)>,
    costs: Vec<i32>,
    ranges: Vec<f64>,
    objects: Vec<SnapshotObjectDto>,
    is_left: bool,
}
impl Observation<'_> {
    fn left(&self) -> bool {
        self.is_left
    }
    fn legal(&self, left: bool, index: usize) -> bool {
        let s = self.ctx.get_game_session_data();
        let p = if left {
            s.left_player_data.borrow()
        } else {
            s.right_player_data.borrow()
        };
        !self.ctx.get_result_checker().check_result()
            && p.valid_card_use(self.ids[index], self.costs[index])
    }
    fn base_target(left: bool, family: &str, z: f32) -> Vector3 {
        let x = match family {
            "aimed" => 17.0,
            "area" | "offensive_drop" | "control" => 14.0,
            "unit" => 5.0,
            "structure" => 3.5,
            "support" => 3.0,
            _ => panic!("unknown target family"),
        };
        Vector3::new(if left { x } else { 18.0 - x }, 0.0, z)
    }
    fn candidate(&self, left: bool, index: usize, z: f32) -> Vector3 {
        let family = self.specs[index].1.as_str();
        let fallback = Self::base_target(left, family, z);
        if z == 5.0 {
            return fallback;
        }
        let own = if left { "LeftPlayer" } else { "RightPlayer" };
        let friendly =
            matches!(family, "support" | "unit" | "structure") || (family == "control" && z == 7.0);
        let snapshot = self.objects.clone();
        let mut targets: Vec<_> = snapshot
            .iter()
            .filter(|o| {
                o.status != ac_sim::game::dto::Status::Destroyed
                    && matches!(o.master.as_str(), "LeftPlayer" | "RightPlayer")
                    && (o.master == own) == friendly
                    && o.gauges.iter().any(|g| {
                        g.category == ac_sim::game::dto::frame::gauge_category::GaugeCategory::Hp
                            && g.value > 0.0
                    })
            })
            .collect();
        if friendly && targets.iter().any(|o| o.prefab != "Player") {
            targets.retain(|o| o.prefab != "Player");
        }
        if targets.is_empty() {
            return fallback;
        }
        if z == 3.0 {
            targets.sort_by(|a, b| {
                let ratio =
                    |o: &&ac_sim::game::dto::frame::snapshot_object_dto::SnapshotObjectDto| {
                        o.gauges
                            .iter()
                            .find(|g| {
                                g.category
                                    == ac_sim::game::dto::frame::gauge_category::GaugeCategory::Hp
                            })
                            .map(|g| g.value / g.max_value.max(1.0))
                            .unwrap_or(1.0)
                    };
                ratio(a)
                    .total_cmp(&ratio(b))
                    .then_with(|| {
                        if left {
                            a.x.total_cmp(&b.x)
                        } else {
                            b.x.total_cmp(&a.x)
                        }
                    })
                    .then_with(|| a.z.total_cmp(&b.z))
            });
            return Vector3::new(
                targets[0].x.clamp(0.0, 18.0),
                0.0,
                targets[0].z.clamp(0.0, 10.0),
            );
        }
        Vector3::new(
            (targets.iter().map(|o| o.x).sum::<f32>() / targets.len() as f32).clamp(0.0, 18.0),
            0.0,
            (targets.iter().map(|o| o.z).sum::<f32>() / targets.len() as f32).clamp(0.0, 10.0),
        )
    }
    fn terrain_rows(&self) -> Vec<Vec<bool>> {
        (0..18)
            .map(|x| {
                (0..10)
                    .map(|z| self.ctx.get_terrain().is_water(x, z))
                    .collect()
            })
            .collect()
    }
    fn candidate_rows(&self) -> Vec<Value> {
        self.ids
            .iter()
            .enumerate()
            .flat_map(|(i, id)| {
                [5.0,3.0,7.0].map(move |z| {
            let p=self.candidate(self.left(),i,z);
            json!({"magic_id":id,"slot":if z==5.0{0}else if z==3.0{1}else{2},"x":p.x,"z":p.z})
        })
            })
            .collect()
    }
    fn legal_at(&self, left: bool, index: usize, z: f32) -> bool {
        if !self.legal(left, index) {
            return false;
        }
        let master = if left {
            Master::LeftPlayer
        } else {
            Master::RightPlayer
        };
        let Some(origin) = self
            .ctx
            .find_player_game_object(master)
            .map(|o| o.get_position())
        else {
            return false;
        };
        let requested = self.candidate(left, index, z);
        let distance = origin.distance(requested);
        let aim = if distance <= self.ranges[index] || distance == 0.0 {
            requested
        } else {
            origin.plus(
                requested
                    .subtract(origin)
                    .normalize()
                    .multiply(self.ranges[index] as f32),
            )
        };
        let Some(magic) = self
            .ctx
            .get_magic_parser()
            .and_then(|p| p.get_magic(self.ids[index]))
        else {
            return false;
        };
        ac_sim::game::service::cast_placement::resolve_spot(
            self.ctx,
            &magic,
            aim,
            origin,
            self.ranges[index],
        )
        .is_some()
    }
}

pub fn supported_magic_ids() -> Result<Vec<i64>, String> {
    serde_json::from_str(IDS).map_err(|_| "invalid compiled ids".into())
}

pub fn observe(ctx: &GameContext, user_id: i64) -> Result<Value, String> {
    let session = ctx.get_session_object().ok_or("session missing")?;
    let side = session.get_user_side(user_id).ok_or("not a participant")?;
    let is_left = side == Master::LeftPlayer;
    let map = match session.get_map().name() {
        "GRASSLAND" => "Grassland",
        "RIVER" => "River",
        _ => return Err("unsupported policy map".into()),
    };
    let specs: Vec<(String, String)> =
        serde_json::from_str(SPECS).map_err(|_| "invalid compiled catalog")?;
    let ids: Vec<i64> = serde_json::from_str(IDS).map_err(|_| "invalid compiled ids")?;
    let params = ctx.get_parameters();
    let costs = specs
        .iter()
        .map(|s| params.get_value(s.0.as_str(), "mana_cost") as i32)
        .collect();
    let ranges = specs
        .iter()
        .map(|s| params.get_value(s.0.as_str(), "range"))
        .collect();
    let objects = ctx
        .get_game_objects()
        .iter()
        .map(|o| snapshot_mapper::to_dto(o))
        .collect();
    let o = Observation {
        ctx,
        ids,
        specs,
        costs,
        ranges,
        objects,
        is_left,
    };
    let s = ctx.get_game_session_data();
    let (own, enemy_hp) = if is_left {
        (s.left_player_data.borrow(), s.right_player_data.borrow().hp)
    } else {
        (s.right_player_data.borrow(), s.left_player_data.borrow().hp)
    };
    let timer = ctx.get_game_timer();
    let duration = timer.get_duration() as f64 / 1000.;
    let elapsed = (timer.get_duration() - timer.get_remaining_time_millis()) as f64 / 1000.;
    let mut mask = vec![true];
    for i in 0..o.ids.len() {
        mask.extend([5., 3., 7.].map(|z| o.legal_at(is_left, i, z)));
    }
    let side = if is_left { "left" } else { "right" };
    Ok(
        json!({"observation_schema":"public-candidates-v5", "frame":ctx.get_frame_num(),
        "objects":o.objects, "candidates":o.candidate_rows(),"terrain":o.terrain_rows(),"magic_ids":o.ids,
        "policy_state":{"own":{"hp":own.hp,"mana":own.mana,"max_mana":params.get_value("player","max_mana"),"cards":own.cards},
          "public":{"initial_hp":params.get_value("player","hp"),"opponent_hp":enemy_hp,"elapsed_seconds":elapsed,
          "duration_seconds":duration,"map":map,"side":side}},
        "scenario":{"side":side,"map":map},"mask":mask,"terminated":ctx.get_result_checker().check_result(),"truncated":false}),
    )
}

const IDS: &str = r#"[1, 2, 3, 5, 7, 8, 9, 10, 11, 12, 16, 17, 18, 19, 20, 21, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 35, 39, 40, 41, 43, 44, 46, 47, 48, 49, 50, 51, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89]"#;
const SPECS: &str = r#"[["ember_spirit_swarm", "unit"], ["water_slime_swarm", "unit"], ["mini_rock_swarm", "unit"], ["wind_spirit", "unit"], ["fire_shot", "aimed"], ["tide_call", "aimed"], ["chain_lightning", "aimed"], ["vine_toss", "aimed"], ["rock_rolling", "aimed"], ["wind_blade", "aimed"], ["life_tree", "support"], ["rock_turret", "structure"], ["wind_totem", "structure"], ["magma_explosion", "area"], ["water_explosion", "area"], ["will_o_wisp", "aimed"], ["frenzy_totem", "control"], ["leafair", "offensive_drop"], ["cannon", "structure"], ["tower", "structure"], ["mana_well", "support"], ["aqua_archer", "unit"], ["rock_golem", "unit"], ["storm_rider", "unit"], ["thunder_spirit", "unit"], ["fire_spirit", "unit"], ["lightning_drop", "offensive_drop"], ["magma_spirit", "unit"], ["healing_totem", "support"], ["sand_storm", "area"], ["tornado_strike", "area"], ["meteor_shower", "offensive_drop"], ["cloud_dragon", "unit"], ["thunder_bird_swarm", "unit"], ["tree_golem", "unit"], ["vine_spirit", "unit"], ["vine_colony", "structure"], ["rock_mage", "unit"], ["rock_drop", "offensive_drop"], ["chicken_commando", "offensive_drop"], ["overgrowth", "area"], ["crater", "structure"], ["zap_mouse", "unit"], ["rallying_totem", "support"], ["lightning_explosion", "area"], ["razor_gale", "area"], ["bubble_generator", "structure"], ["electric_tower", "structure"], ["fire_lord_spirit", "unit"], ["dimension_toad", "unit"], ["towerback", "structure"], ["shock_overload", "area"], ["bubble_spirit", "unit"], ["vine_world", "area"], ["seed_nest", "structure"], ["evil_ent", "unit"], ["sea_serpent", "unit"], ["storm_stag", "unit"], ["wall_golem", "unit"], ["shock_trap", "structure"], ["repair_totem", "support"], ["grass_generator", "support"], ["dragon_tower", "structure"], ["firework_tower", "structure"], ["titan_remnant", "structure"], ["spirit_bomb", "aimed"], ["tidal_warhead", "aimed"], ["boulder_strike", "aimed"], ["bomb_sprite", "unit"], ["earth_call", "unit"], ["rock_blast", "area"], ["bean_shooter", "unit"], ["crater_carrier", "unit"], ["arcane_infantry", "unit"]]"#;
