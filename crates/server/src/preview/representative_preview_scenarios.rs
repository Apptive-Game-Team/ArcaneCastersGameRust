//! Port of `J/preview/RepresentativePreviewScenarios.java`: ordered representative situations;
//! all combat uses current server inputs.

use std::collections::BTreeMap;
use std::rc::Rc;

use ac_sim::game::domain::attack_info::AttackInfo;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use ac_sim::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use ac_sim::game::domain::object::component::mob::mob::Mob;
use ac_sim::game::domain::object::game_object::{GameObject, GameObjectRef};
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::dto::{Effect, Master};

use super::preview_capture::{PreviewCapture, PreviewClip, PreviewSetup};

pub struct RepresentativePreviewScenarios<'a, 'b> {
    selected_name: &'b str,
    setup: &'b PreviewSetup<'a>,
}

/// `object.getComponent(Mob.class)`, which every fixture and unit here has.
pub(super) fn mob(object: &GameObjectRef) -> Rc<dyn Mob> {
    object
        .get_component::<dyn Mob>()
        .unwrap_or_else(|| panic!("{:?} has no Mob", object.get_type()))
}

pub(super) fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(x, y, z)
}

impl<'a, 'b> RepresentativePreviewScenarios<'a, 'b> {
    pub fn new(selected_name: &'b str, setup: &'b PreviewSetup<'a>) -> Self {
        Self {
            selected_name,
            setup,
        }
    }

    fn capture(&self) -> PreviewCapture<'a> {
        PreviewCapture::new(self.setup)
    }

    fn selected(&self, name: &str) -> bool {
        self.selected_name == name
    }

    pub fn capture_all(&self) -> BTreeMap<String, PreviewClip> {
        let mut clips = BTreeMap::new();
        if self.selected("rock_golem") {
            let c = self.capture();
            c.target(Master::RightPlayer, 6.5, 0.0, 5.0);
            c.record(
                &mut clips,
                "rock_golem",
                "ground",
                "지상 공격 · 밀치기",
                "Ground attack · knockback",
                4.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.bean("rock_golem"), v(5.0, 0.0, 5.0));
                    }
                },
            );
        }
        if self.selected("rock_golem") {
            let c = self.capture();
            c.cast(&*c.bean("rock_golem"), v(5.0, 0.0, 5.0));
            let golem = c.pending(PrefabType::RockGolem);
            c.record(
                &mut clips,
                "rock_golem",
                "death",
                "사망 후 바위 잔해",
                "Rock remnant on death",
                3.0,
                |tick| {
                    if tick == 20 {
                        mob(&golem).on_damaged(AttackInfo::new(10000, ElementType::None));
                    }
                },
            );
        }
        if self.selected("wind_spirit") {
            let c = self.capture();
            c.target(Master::RightPlayer, 7.0, 2.0, 5.0);
            c.target(Master::RightPlayer, 7.9, 2.0, 5.8);
            c.record(
                &mut clips,
                "wind_spirit",
                "air",
                "공중 돌진 · 자폭",
                "Air charge · self-destruct",
                4.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.bean("wind_spirit"), v(4.0, 0.0, 5.0));
                    }
                },
            );
        }
        for air in [false, true] {
            if self.selected("towerback") {
                let c = self.capture();
                c.target(
                    Master::RightPlayer,
                    if air { 7.0 } else { 6.0 },
                    if air { 2.0 } else { 0.0 },
                    5.0,
                );
                if air {
                    c.target(Master::RightPlayer, 7.9, 2.0, 5.8);
                }
                c.record(
                    &mut clips,
                    "towerback",
                    if air { "air" } else { "ground" },
                    if air {
                        "공중 공격 · 포탄 범위 피해"
                    } else {
                        "지상 공격"
                    },
                    if air {
                        "Air attack · splash"
                    } else {
                        "Ground attack"
                    },
                    4.0,
                    |tick| {
                        if tick == 12 {
                            c.cast(&*c.bean("towerback"), v(4.5, 0.0, 5.0));
                        }
                    },
                );
            }
        }
        if self.selected("healing_totem") {
            let c = self.capture();
            let ally = c.target(Master::LeftPlayer, 6.0, 0.0, 5.0);
            mob(&ally).on_damaged(AttackInfo::new(500, ElementType::None));
            c.record(
                &mut clips,
                "healing_totem",
                "heal",
                "부상당한 아군 회복",
                "Heal an injured ally",
                4.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.bean("healing_totem"), v(5.0, 0.0, 5.0));
                    }
                },
            );
        }
        for wet in [false, true] {
            if self.selected("fire_shot") {
                let c = self.capture();
                let target = c.target(Master::RightPlayer, 8.0, 0.0, 5.0);
                c.target(Master::RightPlayer, 8.0, 0.0, 5.7);
                if wet {
                    target
                        .get_component::<CommonEffectReceiver>()
                        .unwrap_or_else(|| panic!("fixture without an effect receiver"))
                        .on_receive(Effect::Wet);
                }
                c.record(
                    &mut clips,
                    "fire_shot",
                    if wet { "wet" } else { "burn" },
                    if wet {
                        "젖은 대상 · 상태 상쇄"
                    } else {
                        "명중 · 화상 지속 피해"
                    },
                    if wet {
                        "Wet target · status cancellation"
                    } else {
                        "Impact · burn damage"
                    },
                    5.0,
                    |tick| {
                        if tick == 12 {
                            c.cast(&*c.bean("fire_shot"), v(8.0, 0.0, 5.0));
                        }
                    },
                );
            }
        }
        if self.selected("lightning_explosion") {
            let c = self.capture();
            c.target(Master::RightPlayer, 6.0, 0.0, 5.0);
            c.target(Master::RightPlayer, 6.8, 0.0, 5.0);
            c.target(Master::RightPlayer, 10.0, 0.0, 5.0);
            c.record(
                &mut clips,
                "lightning_explosion",
                "shock",
                "범위 피해 · 감전",
                "Area damage · shock",
                4.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.bean("lightning_explosion"), v(6.0, 0.0, 5.0));
                    }
                },
            );
        }
        if self.selected("sand_storm") {
            let c = self.capture();
            c.target(Master::RightPlayer, 6.5, 0.0, 5.0);
            c.record(
                &mut clips,
                "sand_storm",
                "area",
                "지속 영역 · 지속 피해",
                "Persistent area · ongoing damage",
                5.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.bean("sand_storm"), v(6.0, 0.0, 5.0));
                    }
                },
            );
        }
        for rage in [false, true] {
            if self.selected("frenzy_totem") {
                let c = self.capture();
                // Towerback stays in contact; unlike RockGolem it does not knock targets away.
                c.target(Master::RightPlayer, 6.0, 0.0, 5.0);
                c.cast(&*c.bean("towerback"), v(5.0, 0.0, 5.0));
                c.record(
                    &mut clips,
                    "frenzy_totem",
                    if rage { "rage" } else { "baseline" },
                    if rage {
                        "격분 · 진영 해제와 공격 가속 → 복귀"
                    } else {
                        "격분 전 · 기본 공격 속도"
                    },
                    if rage {
                        "Rage · neutral and faster → restored"
                    } else {
                        "Before rage · normal attacks"
                    },
                    7.0,
                    |tick| {
                        if rage && tick == 12 {
                            c.cast(&*c.bean("frenzy_totem"), v(5.0, 0.0, 5.0));
                        }
                    },
                );
            }
        }
        for medium in [false, true] {
            if self.selected("earth_call") {
                let c = self.capture();
                GameObject::new(
                    Master::LeftPlayer,
                    if medium {
                        PrefabType::MediumRockRemnant
                    } else {
                        PrefabType::RockRemnant
                    },
                    v(6.0, 0.0, 5.0),
                    &c.context,
                );
                c.target(Master::RightPlayer, 7.5, 0.0, 5.0);
                c.record(
                    &mut clips,
                    "earth_call",
                    if medium { "medium" } else { "small" },
                    if medium {
                        "중간 잔해 → 바위 골렘 · 공격"
                    } else {
                        "작은 잔해 → 미니 바위 · 공격"
                    },
                    if medium {
                        "Medium remnant → golem attacks"
                    } else {
                        "Small remnant → mini rock attacks"
                    },
                    5.0,
                    |tick| {
                        if tick == 20 {
                            c.cast(&*c.bean("earth_call"), v(6.0, 0.0, 5.0));
                        }
                    },
                );
            }
        }
        self.capture_expansion(&mut clips);
        clips
    }

    fn capture_expansion(&self, clips: &mut BTreeMap<String, PreviewClip>) {
        for lightning in [false, true] {
            let name = if lightning {
                "lightning_shot"
            } else {
                "water_shot"
            };
            if self.selected(name) {
                let c = self.capture();
                c.target(Master::RightPlayer, 7.0, 0.0, 5.0);
                c.target(Master::RightPlayer, 7.0, 0.0, 5.7);
                let magic = c.bean(name);
                c.record(
                    clips,
                    name,
                    "impact",
                    if lightning {
                        "직격·주변 피해와 감전"
                    } else {
                        "직격·주변 피해와 젖음"
                    },
                    if lightning {
                        "Impact, splash and Shock"
                    } else {
                        "Impact, splash and Wet"
                    },
                    5.0,
                    |tick| {
                        if tick == 12 {
                            c.cast(&*magic, v(7.0, 0.0, 5.0));
                        }
                    },
                );
            }
        }
        if self.selected("lightning_shot") {
            let c = self.capture();
            c.cast(&*c.bean("thunder_bird_swarm"), v(5.0, 0.0, 5.0));
            c.stage_swarm(PrefabType::ThunderBird, 5.0);
            let ally = c.pending(PrefabType::ThunderBird);
            c.record(
                clips,
                "lightning_shot",
                "overcharge",
                "아군 전기 소환수 과충전·추가 번개",
                "Allied lightning summon overcharge and extra shots",
                7.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.bean("lightning_shot"), ally.get_position());
                    }
                    if tick == 45 {
                        c.target(Master::RightPlayer, 6.5, 0.0, 5.0);
                    }
                },
            );
        }
        if self.selected("wind_blade") {
            let c = self.capture();
            c.target(Master::RightPlayer, 5.0, 0.0, 5.0);
            c.target(Master::RightPlayer, 7.0, 0.0, 5.0);
            c.target(Master::RightPlayer, 9.0, 0.0, 5.0);
            c.record(
                clips,
                "wind_blade",
                "pierce",
                "연속 관통·피해 감소",
                "Piercing with damage decay",
                4.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.bean("wind_blade"), v(9.0, 0.0, 5.0));
                    }
                },
            );
        }
        if self.selected("rock_rolling") {
            let c = self.capture();
            c.target(Master::RightPlayer, 6.5, 0.0, 5.0);
            c.record(
                clips,
                "rock_rolling",
                "bounce",
                "적과 충돌 후 반사",
                "Bounce off an enemy",
                4.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.bean("rock_rolling"), v(6.5, 0.0, 5.0));
                    }
                },
            );
        }
        for fire in [false, true] {
            let name = if fire { "fire_drop" } else { "wind_drop" };
            if self.selected(name) {
                let c = self.capture();
                c.target(Master::RightPlayer, 6.0, 0.0, 5.0);
                let magic = c.bean(name);
                c.record(
                    clips,
                    name,
                    "fall",
                    "낙하·직격 피해",
                    "Drop and direct impact",
                    4.0,
                    |tick| {
                        if tick == 12 {
                            c.cast(&*magic, v(6.0, 0.0, 5.0));
                        }
                    },
                );
            }
        }
        for water in [false, true] {
            let name = if water {
                "water_explosion"
            } else {
                "wind_explosion"
            };
            if self.selected(name) {
                let c = self.capture();
                c.target(Master::RightPlayer, 6.5, 0.0, 5.0);
                c.target(Master::RightPlayer, 7.0, 0.0, 5.0);
                c.target(Master::RightPlayer, 10.0, 0.0, 5.0);
                let magic = c.bean(name);
                c.record(
                    clips,
                    name,
                    "area",
                    if water {
                        "범위 피해·화상·공중 띄우기"
                    } else {
                        "범위 피해·밀치기"
                    },
                    if water {
                        "Area damage, Burn and launch"
                    } else {
                        "Area damage and knockback"
                    },
                    4.0,
                    |tick| {
                        if tick == 12 {
                            c.cast(&*magic, v(6.0, 0.0, 5.0));
                        }
                    },
                );
            }
        }
        for medium in [false, true] {
            if self.selected("rock_blast") {
                let c = self.capture();
                GameObject::new(
                    Master::LeftPlayer,
                    if medium {
                        PrefabType::MediumRockRemnant
                    } else {
                        PrefabType::RockRemnant
                    },
                    v(6.0, 0.0, 5.0),
                    &c.context,
                );
                c.target(Master::RightPlayer, 6.5, 0.0, 5.0);
                c.record(
                    clips,
                    "rock_blast",
                    if medium { "medium" } else { "small" },
                    if medium {
                        "중간 잔해 폭발·작은 잔해 잔존"
                    } else {
                        "작은 잔해 폭발·소모"
                    },
                    if medium {
                        "Medium remnant bursts, small remnant remains"
                    } else {
                        "Small remnant bursts and is consumed"
                    },
                    4.0,
                    |tick| {
                        if tick == 12 {
                            c.cast(&*c.bean("rock_blast"), v(6.0, 0.0, 5.0));
                        }
                    },
                );
            }
        }
        for prefab_type in [
            PrefabType::MiniRock,
            PrefabType::ThunderBird,
            PrefabType::WaterSlime,
        ] {
            let name = match prefab_type {
                PrefabType::MiniRock => "mini_rock_swarm",
                PrefabType::ThunderBird => "thunder_bird_swarm",
                _ => "water_slime_swarm",
            };
            if self.selected(name) {
                let c = self.capture();
                c.target(
                    Master::RightPlayer,
                    if prefab_type == PrefabType::WaterSlime {
                        9.0
                    } else {
                        6.5
                    },
                    0.0,
                    5.0,
                );
                let magic = c.bean(name);
                c.record(
                    clips,
                    name,
                    "ground",
                    "무리 소환·지상 공격",
                    "Swarm summon and ground attack",
                    6.0,
                    |tick| {
                        if tick == 12 {
                            c.cast(&*magic, v(4.0, 0.0, 5.0));
                            c.stage_swarm(prefab_type, 4.0);
                        }
                    },
                );
            }
        }
        if self.selected("water_slime_swarm") {
            let c = self.capture();
            let target = c.target(Master::RightPlayer, 9.0, 0.0, 5.0);
            c.record(
                clips,
                "water_slime_swarm",
                "trail",
                "이동 경로 물 필드·젖음",
                "Water trail and Wet",
                6.0,
                |tick| {
                    if tick == 12 {
                        c.cast(&*c.bean("water_slime_swarm"), v(4.0, 0.0, 5.0));
                        c.stage_swarm(PrefabType::WaterSlime, 4.0);
                    }
                    // Place a passive victim onto a real emitted trail; movement/field logic is real.
                    if tick == 55 {
                        let field = c
                            .context
                            .get_active_game_objects()
                            .into_iter()
                            .find(|object| object.get_type() == PrefabType::WaterField);
                        if let Some(field) = field {
                            target.set_position(field.get_position());
                        }
                    }
                },
            );
        }
        if self.selected("thunder_bird_swarm") {
            let c = self.capture();
            c.cast(&*c.bean("thunder_bird_swarm"), v(5.0, 0.0, 5.0));
            c.stage_swarm(PrefabType::ThunderBird, 5.0);
            let dying = c.pending(PrefabType::ThunderBird);
            c.record(
                clips,
                "thunder_bird_swarm",
                "death_energy",
                "사망 낙하·아군 에너지 흡수",
                "Death fall and ally absorption",
                7.0,
                |tick| {
                    if tick == 20 {
                        mob(&dying).on_damaged(AttackInfo::new(10000, ElementType::None));
                    }
                },
            );
        }
    }
}
