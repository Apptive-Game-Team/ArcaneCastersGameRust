"""저장된 콘텐츠 조회 결과에서 계정 정보 없는 실험 입력을 생성한다."""
import argparse
import json
from pathlib import Path


def export(source):
    values = {
        f"{row['object'].lower()}.{row['parameter']}": row["value"]
        for row in source["parameters"] if row["value"] is not None
    }
    # 마법 이름이 몸체 이름과 다른 경우 시전 비용·사거리만 연결한다.
    aliases = {r["magic_name"]: r["game_object_name"]
               for r in source["tables"]["magic_game_object_aliases"]}
    for magic, body in aliases.items():
        for parameter in ("mana_cost", "range"):
            if f"{body}.{parameter}" in values:
                values.setdefault(f"{magic}.{parameter}", values[f"{body}.{parameter}"])
    magic_names = {m["id"]: m["name"] for m in source["tables"]["magics"]}
    parameter_names = {p["id"]: p["name"] for p in source["tables"]["parameters"]}
    for row in source["tables"]["magic_parameters"]:
        if row["value"] is not None:
            values[f"{magic_names[row['magic_id']]}.{parameter_names[row['parameter_id']]}"] = row["value"]
    return {
        "source": "content snapshot " + source["metadata"]["captured_at_kst"],
        "values": dict(sorted(values.items())),
        "magics": [{"id": m["id"], "name": m["name"], "element": (m["element"] or "NONE").upper()}
                   for m in sorted(source["tables"]["magics"], key=lambda m: m["id"])],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(export(json.loads(args.source.read_text(encoding="utf-8"))),
                                      ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
