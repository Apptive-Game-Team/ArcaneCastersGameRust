"""실행 전에 평가 질문과 대조 조건을 고정한다. 변경 후 suite.json도 함께 보관한다."""
import json
from pathlib import Path

LEFT, RIGHT = "LeftPlayer", "RightPlayer"


def position(x, z=5):
    return {"x": x, "y": 0, "z": z}


def fixture(prefab, side, x, z=5):
    return {"prefab": prefab, "side": side, "position": position(x, z)}


def cast(tick, side, magic, x, z=5):
    return {"tick": tick, "side": side, "magic": magic, "position": position(x, z)}


COMMON = ["tree_golem", "rock_golem", "magma_spirit", "dragon_tower", "healing_totem",
          "overgrowth", "seed_nest", "fire_shot", "water_shot", "chain_lightning"]
scenarios = []


def scenario(id, label, question, fixtures, casts=(), mana=120, ticks=800):
    scenarios.append({"id": id, "label": label, "question": question, "durationTicks": ticks,
                      "startingMana": mana, "fixtures": fixtures, "casts": list(casts),
                      "allowedMagics": COMMON})


for gap in [4, 6, 8]:
    scenario(f"tree-rock-{gap}", f"나무 골렘 · 바위 전열 · 거리 {gap}",
             "회복 감소가 바위 병력 상대 전열의 잔여 HP·유지 시간에 미치는 영향",
             [fixture("TreeGolem", LEFT, 6), fixture("AquaArcher", LEFT, 3.5),
              fixture("RockGolem", RIGHT, 6+gap, 4), fixture("RockGolem", RIGHT, 6+gap, 6)])
    scenario(f"magma-rock-{gap}", f"용암 정령 · 바위 전열 · 거리 {gap}",
             "HP 감소로 용암 정령의 생존과 상대 마스터에게 도달하는 압력이 얼마나 줄어드는가",
             [fixture("MagmaSpirit", LEFT, 6), fixture("RockGolem", RIGHT, 6+gap, 4),
              fixture("RockGolem", RIGHT, 6+gap, 6)], ticks=1400)
    scenario(f"support-{gap}", f"회복 토템 · 바위 전열 · 거리 {gap}",
             "토템의 회복 감소가 동일 전열의 잔여 HP·제거 시각에 미치는 영향",
             [fixture("RockGolem", LEFT, 6), fixture("RockGolem", RIGHT, 6+gap, 4),
              fixture("RockGolem", RIGHT, 6+gap, 6)], [cast(0, LEFT, "healing_totem", 5)], ticks=700)

scenario("tree-fire", "나무 골렘 · 불 원소 대응", "회복 감소가 불 원소 대응에서도 과도한 손실을 만드는가",
         [fixture("TreeGolem", LEFT, 6), fixture("EmberSpirit", RIGHT, 11, 4),
          fixture("EmberSpirit", RIGHT, 11, 6), fixture("FireSpirit", RIGHT, 12)], ticks=700)
scenario("tree-overgrowth", "과생장 · 씨앗 2기 진화", "본체 회복 조정이 과생장 진화 병력에도 영향을 미치는가",
         [fixture("SeedSpirit", LEFT, 6, 4.6), fixture("SeedSpirit", LEFT, 6, 5.4),
          fixture("RockGolem", RIGHT, 12, 4), fixture("RockGolem", RIGHT, 12, 6)],
         [cast(0, LEFT, "overgrowth", 6)], ticks=800)

for kind, prefab, spacing in [("water-packed", "WaterSlime", 0.35),
                              ("water-spread", "WaterSlime", 1.1),
                              ("ember", "EmberSpirit", 0.7)]:
    scenario("tower-"+kind, "드래곤 타워 · "+kind, "화염 피해 증가가 소형 무리의 돌파 수·마스터 피해에 미치는 영향",
             [fixture(prefab, RIGHT, 11.5+(i%2)*0.6, 5+(i-2.5)*spacing) for i in range(6)],
             [cast(0, LEFT, "dragon_tower", 6)], ticks=600)

scenario("overgrowth-budget", "과생장 · 빠듯한 시작 마나", "비용 증가가 연속 시전의 성공·마나 여유에 미치는 영향",
         [fixture("RockGolem", RIGHT, 13)],
         [cast(0, LEFT, "overgrowth", 6), cast(25, LEFT, "overgrowth", 6.5),
          cast(100, LEFT, "tree_golem", 6)], mana=35, ticks=700)
scenario("overgrowth-interrupted", "과생장 · 준비 중 화염탄", "준비 중 방해를 받았을 때 비용 증가의 손실",
         [], [cast(0, LEFT, "overgrowth", 6), cast(15, RIGHT, "fire_shot", 6),
              cast(25, LEFT, "overgrowth", 6.5)], mana=35, ticks=700)
scenario("seed-nest-overgrowth", "씨앗 둥지 · 과생장", "생산 대기를 포함한 조합에서 비용 증가가 시전 가능 시점에 미치는 영향",
         [fixture("RockGolem", RIGHT, 13)],
         [cast(0, LEFT, "seed_nest", 5), cast(220, LEFT, "overgrowth", 6.5)], mana=35, ticks=800)
scenario("direct-tree", "나무 골렘 직접 소환 대조", "과생장 비용 변경의 비대상 시나리오가 유지되는가",
         [fixture("RockGolem", RIGHT, 12)], [cast(0, LEFT, "tree_golem", 6)], mana=35, ticks=800)

patches = []


def patch(id, label, question, metric, overrides, prefixes):
    patches.append({"id": id, "label": label, "question": question, "metric": metric,
                    "overrides": overrides,
                    "scenarios": [s["id"] for s in scenarios if any(s["id"].startswith(p) for p in prefixes)]})


patch("tree-heal", "나무 골렘 회복 30 → 20", "전열 유지와 과생장 조합의 손실을 함께 확인한다",
      "TreeGolem의 HP 적분·제거 시각, 양측 마스터 잔여 HP", {"tree_golem.heal_amount": 20}, ["tree-", "direct-tree"])
patch("magma-hp", "용암 정령 HP 1750 → 1500", "HP 하향이 바위 전열 상대 우위를 얼마나 줄이는가",
      "MagmaSpirit 제거 시각·HP 적분, 마스터 잔여 HP", {"magma_spirit.hp": 1500}, ["magma-"])
patch("dragon-damage", "드래곤 화염 피해 30 → 40", "소형 무리 대응이 개선되는가",
      "적 생존 수·HP 적분, 왼쪽 마스터 잔여 HP", {"dragon_flame.damage": 40}, ["tower-"])
patch("totem-heal", "회복 토템 회복 30 → 20", "지원 효율 감소가 전열 유지에 미치는 영향",
      "왼쪽 RockGolem HP 적분·제거 시각, 양측 마스터 잔여 HP", {"healing_totem.damage": -20}, ["support-"])
patch("overgrowth-cost", "과생장 마나 20 → 25", "준비형 조합의 비용 증가가 실제 시전에 미치는 영향",
      "시전 성공·실패, 사용·잔여 마나, 진화한 TreeGolem 수", {"overgrowth.mana_cost": 25},
      ["overgrowth-", "seed-nest-", "tree-overgrowth"])

Path(__file__).with_name("suite.json").write_text(json.dumps({"scenarios": scenarios, "patches": patches,
    "seeds": [0, 17, 91]}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
