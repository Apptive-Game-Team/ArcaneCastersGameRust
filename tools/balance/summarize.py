"""실제 batch 결과에서 조건별 측정값과 비대상 영향을 Markdown으로 출력한다."""
import argparse
import json
from pathlib import Path


def changed(pair):
    return any(pair["baseline"][k] != pair["candidate"][k]
               for k in ("tick", "metrics", "bodies", "casts"))


def hp_seconds(run):
    return sum(body["hpSeconds"] for body in run["bodies"] if body["side"] == "LeftPlayer")


def failures(run):
    return ", ".join(c["command"]["magic"]+": "+c["error"] for c in run["casts"] if not c["success"]) or "없음"


def summarize(report):
    pairs = report["pairs"]
    controls = [p for p in pairs if not p["targeted"]]
    spillovers = [p for p in controls if changed(p)]
    lines = ["# 2026-11-16 밸런스 후보 5개 대조 실험", "",
             f"콘텐츠: {report['snapshotSource']}", "",
             f"- Snapshot hash: `{report['snapshotHash']}`",
             f"- 기준 commit: `{report['codeRevision']}`",
             f"- 실행기 source hash: `{report['engineSourceHash']}`",
             f"- 실험: {len(pairs)}쌍, 총 {len(pairs)*2}개 전투. 18개 조건 × seed 3개 × 후보 5개.",
             f"- 비대상 대조군: {len(controls)}쌍 중 {len(spillovers)}쌍에서 전투 결과·상태 변화.", "",
             "운영 수치를 변경하지 않았다. 아래 수치는 가설 검증용이며 최종 패치 채택을 뜻하지 않는다.", "",
             "## 후보와 사전 평가 질문", ""]
    for patch in report["suite"]["patches"]:
        lines.extend([f"- **{patch['label']}**: {patch['question']}. 지표: {patch['metric']}."])
    lines.extend(["", "## 조건별 결과", "",
                  "아래는 seed 0의 예시다. 전체 seed와 실패한 시전은 report.json에 포함한다. HP 적분은 왼쪽 모든 병력의 합으로, 병력 구성이 다른 행끼리 효율을 비교하는 수치가 아니다.", "",
                  "| 후보 | 시나리오 | 종료 시각 기존→수정 | 마스터 HP 왼쪽:오른쪽 기존→수정 | 왼쪽 병력 HP 적분 기존→수정 | 왼쪽 사용 마나 기존→수정 |",
                  "|---|---|---|---|---|---|"])
    for pair in pairs:
        if not pair["targeted"] or pair["seed"] != report["suite"]["seeds"][0]:
            continue
        b, c = pair["baseline"], pair["candidate"]
        hp = lambda r: ":".join(map(str, r["metrics"]["playerHp"]))
        lines.append(f"| {pair['patchId']} | {pair['scenarioId']} | {b['tick']/20:.2f}→{c['tick']/20:.2f}초 | {hp(b)}→{hp(c)} | {hp_seconds(b):.0f}→{hp_seconds(c):.0f} | {b['metrics']['manaSpent'][0]}→{c['metrics']['manaSpent'][0]} |")
    lines.extend(["", "## 비대상 시나리오에서 발견된 영향", ""])
    for patch, scenario in sorted({(p["patchId"], p["scenarioId"]) for p in spillovers}):
        lines.append(f"- `{patch}` → `{scenario}`: seed 3개에서 변화. 초기 대상 목록 밖의 관련 조합 영향이며 추가 검토 대상으로 남긴다.")
    lines.extend(["", "## 예약 시전 실패", ""])
    for pair in pairs:
        if pair["targeted"] and pair["seed"] == report["suite"]["seeds"][0] and any(not c["success"] for run in (pair["baseline"], pair["candidate"]) for c in run["casts"]):
            lines.append(f"- `{pair['patchId']}` / `{pair['scenarioId']}`: 기존 [{failures(pair['baseline'])}], 수정 [{failures(pair['candidate'])}].")
    lines.extend(["", "## 해석 범위", ""] + ["- "+s for s in report["limitations"]])
    lines.append("- seed 3개의 반복은 사람의 플레이 분포나 신뢰구간을 대표하지 않는다. 수치 조정의 최종 판단에는 직접 플레이가 필요하다.")
    return "\n".join(lines)+"\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("report", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.write_text(summarize(json.loads(args.report.read_text(encoding="utf-8"))), encoding="utf-8")
