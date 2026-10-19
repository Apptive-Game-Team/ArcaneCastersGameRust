//! Port of `J/preview/RemainingPreviewScenarios.java`: catalog situations beyond the
//! representative set.

use std::collections::BTreeMap;

use ac_sim::game::domain::attack_info::AttackInfo;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::object::component::physic::rigid_body::RigidBody;
use ac_sim::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use ac_sim::game::domain::object::game_object::{GameObject, GameObjectRef};
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::dto::Master;

use super::preview_capture::{PreviewCapture, PreviewClip, PreviewSetup};
use super::representative_preview_scenarios::{mob, v};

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

const AREA_MAGICS: [&str; 11] = [
    "rock_drop",
    "nature_drop",
    "lightning_drop",
    "meteor_shower",
    "leafair",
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
            "leafair",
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
        let target_x = if name == "crater" { 5.5 } else { 7.0 };
        let height = if air { 2.0 } else { 0.0 };
        c.target(Master::RightPlayer, target_x, height, 5.0);
        if AREA_UNITS.contains(&name) {
            if name == "sea_serpent" {
                // Collinear victims and an untouched off-axis control explain the beam.
                c.target(Master::RightPlayer, 5.8, height, 5.0);
                c.target(Master::RightPlayer, 8.2, height, 5.0);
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
                "firework_tower",
            ]
            .contains(&name)
            {
                c.target(Master::RightPlayer, 8.2, height, 5.8);
                c.target(Master::RightPlayer, 6.5, height, 6.4);
            } else {
                // Small splash: don't enlarge mechanics to fit the display.
                c.target(Master::RightPlayer, 7.9, height, 5.8);
                c.target(Master::RightPlayer, 6.9, height, 6.1);
            }
        }
        let area = AREA_MAGICS.contains(&name);
        let mut duration = if name.ends_with("slime_nest") || name == "fire_lord_spirit" {
            14.0
        } else {
            9.0
        };
        if name == "fire_spirit" {
            duration = 3.5;
        }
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
                        4.0
                    };
                    c.cast(&*magic, v(x, if air && area { 2.0 } else { 0.0 }, 5.0));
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
            let ally = c.target(Master::LeftPlayer, 5.0, 0.0, 5.0);
            mob(&ally).on_damaged(AttackInfo::new(400, ElementType::None));
            c.record(
                clips,
                name,
                "support",
                "아군 회복·보호",
                "Ally healing or protection",
                5.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic(name), v(4.0, 0.0, 5.0));
                    }
                },
            );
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
                5.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic("rallying_totem"), v(6.0, 0.0, 5.0));
                    }
                },
            );
        }
        if selected == "repair_totem" {
            let c = self.capture();
            GameObject::new(
                Master::LeftPlayer,
                PrefabType::GroundTower,
                v(5.0, 0.0, 5.0),
                &c.context,
            );
            GameObject::new(
                Master::LeftPlayer,
                PrefabType::GroundTower,
                v(10.0, 0.0, 5.0),
                &c.context,
            );
            c.record(
                clips,
                "repair_totem",
                "preserve",
                "건물 수명 유지·종료 후 소멸",
                "Building lifetime preserved, resumes after aura",
                10.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic("repair_totem"), v(4.0, 0.0, 5.0));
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
                "마나 충전 속도 증가·종료 후 복귀",
                "Mana charge rate rises and restores",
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
            c.target(Master::RightPlayer, 6.0, 0.0, 5.0);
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
        if selected == "grass_generator" {
            let c = self.capture();
            let enemy = c.target(Master::RightPlayer, 5.75, 0.0, 5.0);
            let ally = c.target(Master::LeftPlayer, 6.0, 0.0, 5.0);
            mob(&ally).on_damaged(AttackInfo::new(500, ElementType::None));
            mob(&enemy).on_damaged(AttackInfo::new(500, ElementType::None));
            c.record(
                clips,
                "grass_generator",
                "grass",
                "잎 필드 확장·속박·현재 서버 회복 대상",
                "Leaf carpet, snare and current server healing recipients",
                10.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic("grass_generator"), v(4.0, 0.0, 5.0));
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
            let ally = c.target(Master::LeftPlayer, 5.0, 0.0, 5.0);
            let control = c.target(Master::LeftPlayer, 10.0, 0.0, 5.0);
            ally.add_component(TimedSelfDestroyer::new(&ally, 6.0));
            control.add_component(TimedSelfDestroyer::new(&control, 6.0));
            mob(&ally).on_damaged(AttackInfo::new(500, ElementType::None));
            c.record(
                clips,
                name,
                "ally_recovery",
                "아군 체력 회복·수명 재충전",
                "Ally HP healing and lifetime refill",
                11.0,
                |tick| {
                    if tick == 50 {
                        c.cast(&*c.magic(name), v(5.0, 0.0, 5.0));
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
                v(6.0, 0.0, 5.0),
                &c.context,
            );
            c.record(
                clips,
                name,
                "panic",
                "적 유닛 접근·도주·자식 소환",
                "Approaching enemy unit, panic and child summons",
                6.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic(name), v(4.0, 0.0, 5.0));
                    }
                },
            );
        }
        if name == "evil_ent" {
            for heavy in [false, true] {
                let c = self.capture();
                let victim = c.target(Master::RightPlayer, 8.0, 0.0, 5.0);
                if heavy {
                    replace_rigid_body(&victim, 100);
                }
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
                    8.0,
                    |tick| {
                        if tick == 12 {
                            c.cast(&*c.magic(name), v(4.0, 0.0, 5.0));
                        }
                    },
                );
            }
        }
        if name == "sea_serpent" {
            let c = self.capture();
            c.target(Master::RightPlayer, 10.0, 0.0, 5.0);
            c.record(
                clips,
                name,
                "water_trail",
                "이동 경로 물 필드·젖음",
                "Movement water trail and Wet",
                7.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic(name), v(3.0, 0.0, 5.0));
                    }
                },
            );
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
        let electric_death = match name {
            "thunder_spirit" => Some(PrefabType::ThunderSpirit),
            "storm_rider" => Some(PrefabType::StormRider),
            "zap_mouse" => Some(PrefabType::ZapMouse),
            _ => None,
        };
        if let Some(prefab_type) = electric_death {
            let c = self.capture();
            let cast = c.cast(&*c.magic(name), v(5.0, 0.0, 5.0));
            let unit = cast
                .into_iter()
                .find(|object| object.get_type() == prefab_type)
                .unwrap_or_else(|| panic!("No value present: {prefab_type:?}"));
            let absorber = GameObject::new(
                Master::LeftPlayer,
                PrefabType::ElectricSlime,
                v(5.3, 0.0, 5.0),
                &c.context,
            );
            c.record(
                clips,
                name,
                "death_energy",
                "사망·아군 전기 에너지 흡수",
                "Combat death and allied energy absorption",
                4.0,
                |tick| {
                    if tick == 24 {
                        absorber.set_position(unit.get_position().plus_xyz(0.1, 0.0, 0.0));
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
            c.target(Master::RightPlayer, 6.0, 0.0, 5.0);
            c.target(
                Master::RightPlayer,
                7.0,
                0.0,
                if name == "sea_serpent" { 5.0 } else { 5.5 },
            );
            if name == "sea_serpent" {
                c.target(Master::RightPlayer, 7.0, 0.0, 7.0);
            }
            c.record(
                clips,
                name,
                "multiple",
                "복수 대상·공격 방식",
                "Multiple targets and attack mode",
                6.0,
                |tick| {
                    if tick == 12 {
                        let x = if name == "chain_lightning" { 7.0 } else { 4.0 };
                        c.cast(&*c.magic(name), v(x, 0.0, 5.0));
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
            let seed_x = if name == "vine_world" || name == "overgrowth" {
                6.0
            } else {
                3.0
            };
            GameObject::new(
                Master::LeftPlayer,
                PrefabType::SeedSpirit,
                v(seed_x, 0.0, 5.0),
                &c.context,
            );
            c.target(Master::RightPlayer, seed_x, 0.0, 5.3);
            c.record(
                clips,
                name,
                "evolution",
                "씨앗 정령 진화·진화 후 공격",
                "Seed evolution and evolved attack",
                6.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.magic(name), v(6.0, 0.0, 5.0));
                    }
                },
            );
        }
        if name == "tree_golem" {
            let c = self.capture();
            let unit = GameObject::new(
                Master::LeftPlayer,
                PrefabType::TreeGolem,
                v(3.0, 0.0, 5.0),
                &c.context,
            );
            let ally = c.target(Master::LeftPlayer, 4.1, 0.0, 5.0);
            c.target(Master::RightPlayer, 8.0, 0.0, 5.0);
            mob(&unit).on_damaged(AttackInfo::new(400, ElementType::None));
            mob(&ally).on_damaged(AttackInfo::new(400, ElementType::None));
            c.record(
                clips,
                name,
                "healing_trail",
                "자가 회복·잎 경로·아군 회복",
                "Self healing and allied leaf-trail healing",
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
