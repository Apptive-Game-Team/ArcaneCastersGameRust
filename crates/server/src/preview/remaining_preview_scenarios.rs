//! Port of `J/preview/RemainingPreviewScenarios.java`: catalog situations beyond the
//! representative set.

use std::collections::BTreeMap;

use ac_sim::game::domain::attack_info::AttackInfo;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::object::component::component::Component;
use ac_sim::game::domain::object::component::mob::statemachine::attacker::{
    cloud_dragon_mob::CloudDragonMob, evil_ent_mob::EvilEntMob,
};
use ac_sim::game::domain::object::component::physic::rigid_body::RigidBody;
use ac_sim::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use ac_sim::game::domain::object::game_object::{GameObject, GameObjectRef};
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::stat::Stat;
use ac_sim::game::dto::Master;
use ac_sim::game::service::system::{
    game_object_add_remote_system::GameObjectAddRemoteSystem, game_system::GameSystem,
};

use super::preview_capture::{PreviewCapture, PreviewClip, PreviewSetup};
use super::representative_preview_scenarios::{injured_ally, mob, v};

const AREA_UNITS: [&str; 12] = [
    "tower",
    "bubble_spirit",
    "fire_spirit",
    "cloud_dragon",
    "sea_serpent",
    "electric_tower",
    "dragon_tower",
    "bomb_sprite",
    "firework_tower",
    "magma_spirit",
    "crater_carrier",
    "titan_remnant",
];

const AREA_MAGICS: [&str; 10] = [
    "rock_drop",
    "nature_drop",
    "lightning_drop",
    "meteor_shower",
    "magma_explosion",
    "overgrowth",
    "razor_gale",
    "shock_overload",
    "vine_world",
    "tornado_strike",
];

pub struct RemainingPreviewScenarios<'a, 'b> {
    selected_name: &'b str,
    setup: &'b PreviewSetup<'a>,
}

impl<'a, 'b> RemainingPreviewScenarios<'a, 'b> {
    pub fn new(selected_name: &'b str, setup: &'b PreviewSetup<'a>) -> Self {
        Self {
            selected_name,
            setup,
        }
    }

    fn capture(&self) -> PreviewCapture<'a> {
        PreviewCapture::new(self.setup)
    }

    pub fn capture_all(&self) -> BTreeMap<String, PreviewClip> {
        let mut clips = BTreeMap::new();
        // Each row is a production attack-mode contract, not art-derived inference.
        for name in [
            "aqua_archer",
            "rock_mage",
            "vine_spirit",
            "cloud_dragon",
            "sea_serpent",
            "evil_ent",
            "fire_lord_spirit",
            "electric_tower",
        ] {
            self.attack(&mut clips, name, false);
            self.attack(&mut clips, name, true);
        }
        for name in ["tower", "bubble_spirit"] {
            self.attack(&mut clips, name, true);
        }
        for name in [
            "cannon",
            "rock_turret",
            "fire_spirit",
            "thunder_spirit",
            "magma_spirit",
            "wall_golem",
            "tree_golem",
            "storm_rider",
            "storm_stag",
            "zap_mouse",
            "chicken_commando",
            "bomb_sprite",
            "bean_shooter",
            "arcane_infantry",
            "electric_spearman",
            "stone_gargoyle",
            "crater_carrier",
            "ember_spirit_swarm",
            "seed_spirit_swarm",
            "fire_slime_nest",
            "rock_slime_nest",
            "lightning_slime_nest",
            "wind_slime_nest",
            "seed_nest",
            "vine_colony",
            "titan_remnant",
            "nature_slime_nest",
            "pve_water_slime_nest",
            "dimension_toad",
            "firework_tower",
            "crater",
        ] {
            self.attack(&mut clips, name, false);
        }
        for name in [
            "rock_drop",
            "nature_drop",
            "lightning_drop",
            "meteor_shower",
            "magma_explosion",
            "overgrowth",
            "razor_gale",
            "shock_overload",
            "vine_world",
            "boulder_strike",
            "chain_lightning",
            "tidal_warhead",
            "tide_call",
            "vine_fan",
            "vine_toss",
            "tornado_strike",
        ] {
            self.attack(&mut clips, name, false);
        }
        // Fixed ground-level forward flame, not target-seeking anti-air.
        self.attack(&mut clips, "dragon_tower", false);

        self.support(&mut clips);
        self.secondary(&mut clips);
        clips
    }

    fn attack(&self, clips: &mut BTreeMap<String, PreviewClip>, name: &str, air: bool) {
        if self.selected_name != name {
            return;
        }
        let c = self.capture();
        let spawn_x = match name {
            "firework_tower" => 3.4,
            "storm_stag" => 2.8,
            "chicken_commando" => 5.3,
            _ => 4.0,
        };
        let z = match name {
            "fire_lord_spirit" | "chicken_commando" => 3.8,
            "bomb_sprite" => 3.0,
            "sea_serpent" => 3.7,
            "tornado_strike" => 2.5,
            "storm_stag" => 3.8,
            _ => 5.0,
        };
        let target_x = match name {
            "crater" => 5.5,
            "firework_tower" => spawn_x + self.setup.inputs["firework_tower.attack_offset"] as f32,
            // 소환 직후 도망가지 않도록 감지 범위 밖에 표적을 둔다.
            "storm_stag" => 9.3,
            _ => 7.0,
        };
        let height = if air { 2.0 } else { 0.0 };
        c.target(Master::RightPlayer, target_x, height, z);
        if AREA_UNITS.contains(&name) {
            if name == "sea_serpent" {
                // Collinear victims and an untouched off-axis control explain the beam.
                c.target(Master::RightPlayer, 5.8, height, z);
                c.target(Master::RightPlayer, 8.2, height, z);
            } else if name == "firework_tower" {
                c.target(Master::RightPlayer, target_x - 0.8, height, 5.95);
                c.target(Master::RightPlayer, target_x + 0.9, height, 4.15);
            } else if name == "magma_spirit" {
                // OnStartAttacker uses body-edge CombatRange, whereas these
                // passive fixtures have trigger-only colliders (no body radius).
                c.target(Master::RightPlayer, 7.65, 0.0, 5.7);
                c.target(Master::RightPlayer, 7.0, 0.0, 4.1);
            } else if [
                "cloud_dragon",
                "electric_tower",
                "fire_spirit",
                "bomb_sprite",
            ]
            .contains(&name)
            {
                c.target(Master::RightPlayer, 8.2, height, z + 0.8);
                c.target(Master::RightPlayer, 6.5, height, z + 1.4);
            } else {
                // Small splash: don't enlarge mechanics to fit the display.
                c.target(Master::RightPlayer, 7.9, height, 5.8);
                c.target(Master::RightPlayer, 6.9, height, 6.1);
            }
        }
        let area = AREA_MAGICS.contains(&name);
        let duration = match name {
            "boulder_strike" | "tidal_warhead" | "fire_spirit" => 3.5,
            "rock_drop" | "nature_drop" | "vine_toss" | "tide_call" | "chain_lightning"
            | "shock_overload" => 4.0,
            "magma_explosion" | "firework_tower" | "tornado_strike" | "razor_gale" => 5.5,
            "chicken_commando" | "lightning_drop" | "stone_gargoyle" | "electric_spearman" => 6.0,
            "fire_lord_spirit" => 14.0,
            _ if name.ends_with("slime_nest") => 14.0,
            _ => 9.0,
        };
        c.record(
            clips,
            name,
            if air { "air" } else { "ground" },
            if air {
                "공중 공격"
            } else {
                "지상 공격"
            },
            if air { "Air attack" } else { "Ground attack" },
            duration,
            |tick| {
                if tick == 12 {
                    let magic = c.magic(name);
                    let x = if area || c.is_shoot_magic(name) {
                        target_x
                    } else {
                        spawn_x
                    };
                    c.cast(&*magic, v(x, if air && area { 2.0 } else { 0.0 }, z));
                    if name == "chicken_commando" {
                        // Show only the visible part of the descent in the small preview.
                        let chicken = c.pending(PrefabType::ChickenCommando);
                        let mut position = chicken.get_position();
                        position.y = position.y.min(3.0);
                        c.stage_position(&chicken, position);
                    }
                }
            },
        );
    }

    fn support(&self, clips: &mut BTreeMap<String, PreviewClip>) {
        let selected = self.selected_name;
        for name in ["life_tree", "bubble_generator"] {
            if selected != name {
                continue;
            }
            let c = self.capture();
            let (ko, en) = if name == "life_tree" {
                injured_ally(&c, 6.5);
                ("부상당한 아군 회복", "Heal an injured ally")
            } else {
                c.target(Master::LeftPlayer, 6.5, 0.0, 5.0);
                ("아군에게 거품 보호막 부여", "Shield an ally with bubbles")
            };
            c.record(clips, name, "support", ko, en, 5.0, |tick| {
                if tick == 12 {
                    c.cast(&*c.magic(name), v(4.0, 0.0, 5.0));
                }
            });
        }
        if selected == "rallying_totem" {
            let c = self.capture();
            GameObject::new(
                Master::LeftPlayer,
                PrefabType::AquaArcher,
                v(3.0, 0.0, 5.0),
                &c.context,
            );
            c.record(
                clips,
                "rallying_totem",
                "rally",
                "집결 이동·고무",
                "Rally movement and Inspired",
                6.5,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic("rallying_totem"), v(6.0, 0.0, 5.0));
                    }
                },
            );
        }
        if selected == "repair_totem" {
            let c = self.capture();
            // Show two turrets near expiry. Only the one in range survives the comparison.
            let turrets = aging_turrets(&c);
            c.record(
                clips,
                "repair_totem",
                "preserve",
                "범위 안 포탑의 수명 유지",
                "Pause the nearby turret lifetime",
                8.0,
                |tick| {
                    if tick == 0 {
                        age_turrets(&c, &turrets);
                    }
                    if tick == 12 {
                        c.cast(&*c.magic("repair_totem"), v(4.0, 0.0, 5.0));
                    }
                    if tick == 80 {
                        for object in c.context.get_active_game_objects() {
                            if object.get_type() == PrefabType::RepairTotem {
                                object.destroy();
                            }
                        }
                    }
                },
            );
        }
        if selected == "mana_well" {
            let c = self.capture();
            c.record(
                clips,
                "mana_well",
                "mana",
                "우물이 유지되는 동안 마나 충전량 +80%",
                "+80% mana regeneration while the well stands",
                6.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic("mana_well"), v(5.0, 0.0, 5.0));
                    }
                    if tick == 70 {
                        c.context
                            .get_active_game_objects()
                            .into_iter()
                            .find(|object| object.get_type() == PrefabType::ManaWell)
                            .unwrap_or_else(|| panic!("No value present: ManaWell"))
                            .destroy();
                    }
                },
            );
        }
        if selected == "wind_totem" {
            let c = self.capture();
            c.target(Master::RightPlayer, 6.0, 0.0, 5.0);
            c.record(
                clips,
                "wind_totem",
                "push",
                "전방 영역 밀치기",
                "Push a target in the forward volume",
                5.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic("wind_totem"), v(4.0, 0.0, 5.0));
                    }
                },
            );
        }
        if selected == "shock_trap" {
            let c = self.capture();
            let unit = c.target(Master::RightPlayer, 6.0, 0.0, 5.0);
            mob(&unit).get_speed().replace(Stat::new(1.0));
            c.record(
                clips,
                "shock_trap",
                "trigger",
                "적 접근·지연 감전",
                "Enemy proximity, delayed shock",
                5.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic("shock_trap"), v(4.0, 0.0, 5.0));
                    }
                },
            );
        }
        if selected == "will_o_wisp" {
            let c = self.capture();
            GameObject::new(
                Master::RightPlayer,
                PrefabType::MiniRock,
                v(6.0, 0.0, 5.0),
                &c.context,
            );
            c.target(Master::RightPlayer, 8.0, 0.0, 5.0);
            c.record(
                clips,
                "will_o_wisp",
                "control",
                "진영 전환·이전 아군 공격",
                "Change ownership and attack former side",
                7.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic("will_o_wisp"), v(6.0, 0.0, 5.0));
                    }
                },
            );
        }
        if selected == "spirit_bomb" {
            let c = self.capture();
            c.target(Master::LeftPlayer, 3.0, 0.0, 6.0);
            c.target(Master::RightPlayer, 7.0, 0.0, 5.0);
            c.record(
                clips,
                "spirit_bomb",
                "channel",
                "아군 체력 흡수·네 번 빔 피해",
                "Ally HP absorption and four beam ticks",
                6.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic("spirit_bomb"), v(9.0, 0.0, 5.0));
                    }
                },
            );
        }
    }

    fn secondary(&self, clips: &mut BTreeMap<String, PreviewClip>) {
        let name = self.selected_name;
        if name == "leafair" {
            let c = self.capture();
            let turrets = aging_turrets(&c);
            c.record(
                clips,
                name,
                "ally_recovery",
                "아군 포탑 체력과 수명 회복",
                "Restore allied turret HP and lifetime",
                5.5,
                |tick| {
                    if tick == 0 {
                        age_turrets(&c, &turrets);
                        let turret = mob(&turrets[0]);
                        turret.mob_base().set_hp((turret.get_max_hp() / 3).max(1));
                    }
                    if tick == 12 {
                        c.cast(&*c.magic(name), turrets[0].get_position());
                    }
                },
            );
        }
        if ["fire_spirit", "magma_spirit", "cloud_dragon"].contains(&name) {
            let c = self.capture();
            c.target(
                Master::RightPlayer,
                4.9,
                if name == "cloud_dragon" { 2.0 } else { 0.0 },
                5.0,
            );
            c.record(
                clips,
                name,
                "aura",
                "주변 상태 효과",
                "Nearby status aura",
                3.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic(name), v(4.0, 0.0, 5.0));
                    }
                },
            );
        }
        if name == "dimension_toad" {
            let c = self.capture();
            GameObject::new(
                Master::RightPlayer,
                PrefabType::MiniRock,
                v(9.0, 0.0, 4.0),
                &c.context,
            );
            c.record(
                clips,
                name,
                "panic",
                "적 유닛 접근·도주·자식 소환",
                "Approaching enemy unit, panic and child summons",
                3.7,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic(name), v(7.0, 0.0, 4.0));
                    }
                },
            );
        }
        if name == "evil_ent" {
            for heavy in [false, true] {
                let c = self.capture();
                let victim = c.target(Master::RightPlayer, 8.0, 0.0, 5.0);
                replace_rigid_body(&victim, if heavy { 100 } else { 1 });
                c.record(
                    clips,
                    name,
                    if heavy { "heavy_punch" } else { "pull" },
                    if heavy {
                        "무거운 적·일반 주먹"
                    } else {
                        "끌어오기·화염 주먹·화상"
                    },
                    if heavy {
                        "Heavy victim, punch without pull"
                    } else {
                        "Grab, pull, fire fist and Burn"
                    },
                    5.0,
                    |tick| {
                        if tick == 12 {
                            c.cast(&*c.magic(name), v(4.0, 0.0, 5.0));
                        }
                        if tick == 24 {
                            for object in c.context.get_active_game_objects() {
                                if let Some(ent) = object.get_component::<EvilEntMob>() {
                                    ent.set_pull_charges(1);
                                }
                            }
                        }
                    },
                );
            }
        }
        let rock_death = match name {
            "wall_golem" => Some(PrefabType::WallGolem),
            "magma_spirit" => Some(PrefabType::MagmaSpirit),
            "cannon" => Some(PrefabType::GroundCannon),
            "tower" => Some(PrefabType::GroundTower),
            "titan_remnant" => Some(PrefabType::TitanRemnant),
            _ => None,
        };
        if let Some(prefab_type) = rock_death {
            let c = self.capture();
            let unit = GameObject::new(
                Master::LeftPlayer,
                prefab_type,
                v(5.0, 0.0, 5.0),
                &c.context,
            );
            c.record(
                clips,
                name,
                "death",
                "사망·바위 잔해",
                "Combat death and rock remnant",
                4.0,
                |tick| {
                    if tick == 24 {
                        mob(&unit).on_damaged(AttackInfo::new(100000, ElementType::None));
                    }
                },
            );
        }
        if [
            "rock_mage",
            "cloud_dragon",
            "sea_serpent",
            "chain_lightning",
        ]
        .contains(&name)
        {
            let c = self.capture();
            // Start with the special almost charged, before presenting targets.
            if name == "cloud_dragon" {
                c.cast(&*c.magic(name), v(4.0, 0.0, 5.0));
                let dragon = c.pending(PrefabType::CloudDragon);
                GameObjectAddRemoteSystem.update(&c.context);
                let cooldown = self.setup.inputs["cloud_dragon.chain_lightning_cooldown"] as f32;
                if cooldown > 1.5 {
                    c.context.set_delta_time(cooldown - 1.5);
                    dragon
                        .get_component::<CloudDragonMob>()
                        .expect("cloud dragon")
                        .update();
                    c.context.set_delta_time(super::preview_capture::DT);
                }
            }
            let z = if name == "sea_serpent" { 3.7 } else { 5.0 };
            c.target(Master::RightPlayer, 6.0, 0.0, z);
            c.target(
                Master::RightPlayer,
                7.5,
                0.0,
                if name == "sea_serpent" { z } else { 5.85 },
            );
            if name == "chain_lightning" || name == "cloud_dragon" {
                c.target(Master::RightPlayer, 9.0, 0.0, 4.75);
            }
            if name == "sea_serpent" {
                c.target(Master::RightPlayer, 7.0, 0.0, 6.0);
            }
            c.record(
                clips,
                name,
                "multiple",
                "복수 대상·공격 방식",
                "Multiple targets and attack mode",
                if name == "chain_lightning" { 3.5 } else { 6.0 },
                |tick| {
                    if tick == 12 && name != "cloud_dragon" {
                        let x = if name == "chain_lightning" { 7.0 } else { 4.0 };
                        c.cast(&*c.magic(name), v(x, 0.0, z));
                    }
                },
            );
        }
        if name == "crater" {
            let c = self.capture();
            c.record(
                clips,
                name,
                "landing",
                "불씨 착지·중립 화염 필드",
                "Ember landing and neutral fire fields",
                7.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic(name), v(5.0, 0.0, 5.0));
                    }
                },
            );
        }
        if [
            "overgrowth",
            "vine_world",
            "vine_toss",
            "vine_fan",
            "vine_colony",
        ]
        .contains(&name)
        {
            let c = self.capture();
            let seed_x = match name {
                "vine_world" | "overgrowth" => 6.0,
                "vine_colony" => 5.0,
                _ => 4.0,
            };
            GameObject::new(
                Master::LeftPlayer,
                PrefabType::SeedSpirit,
                v(seed_x, 0.0, 5.0),
                &c.context,
            );
            let target_x = match name {
                "vine_colony" => seed_x + 1.4,
                _ => seed_x + 2.2,
            };
            c.target(Master::RightPlayer, target_x, 0.0, 5.0);
            c.record(
                clips,
                name,
                "evolution",
                "씨앗 정령 진화·진화 후 공격",
                "Seed evolution and evolved attack",
                6.0,
                |tick| {
                    if tick == 12 {
                        let location = if name == "vine_colony" {
                            v(3.8, 0.0, 6.1)
                        } else {
                            v(6.0, 0.0, 5.0)
                        };
                        c.cast(&*c.magic(name), location);
                    }
                },
            );
        }
        if name == "tree_golem" {
            let c = self.capture();
            let unit = GameObject::new(
                Master::LeftPlayer,
                PrefabType::TreeGolem,
                v(4.5, 0.0, 5.0),
                &c.context,
            );
            c.target(Master::RightPlayer, 8.0, 0.0, 5.0);
            mob(&unit).on_damaged(AttackInfo::new(400, ElementType::None));
            c.record(
                clips,
                name,
                "self_healing",
                "자가 회복",
                "Self-healing",
                7.0,
                |_| {},
            );
        }
    }
}

/// `getComponents().remove(getComponent(RigidBody.class))` then `getComponents().add(new
/// RigidBody(victim, mass))`.
fn replace_rigid_body(victim: &GameObjectRef, mass: i32) {
    if let Some(rigid_body) = victim.get_component::<RigidBody>() {
        victim.remove_component_immediately(&*rigid_body);
    }
    victim.add_component_immediately(RigidBody::new(victim, mass));
}

// Two identical buildings start near expiry. Only the nearer one receives support.
fn aging_turrets(c: &PreviewCapture) -> [GameObjectRef; 2] {
    [5.65, 9.0].map(|x| {
        GameObject::new(
            Master::LeftPlayer,
            PrefabType::RockTurret,
            v(x, 0.0, 5.0),
            &c.context,
        )
    })
}

fn age_turrets(c: &PreviewCapture, turrets: &[GameObjectRef; 2]) {
    for turret in turrets {
        let timer = turret
            .get_component::<TimedSelfDestroyer>()
            .expect("turret lifetime");
        let age = (timer.remaining_time() - 3.5).max(0.0);
        c.context.set_delta_time(age);
        timer.update();
        c.context.set_delta_time(super::preview_capture::DT);
    }
}
