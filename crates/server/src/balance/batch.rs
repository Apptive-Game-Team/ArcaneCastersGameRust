use std::collections::BTreeMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use anyhow::{Result, ensure};
use serde::Serialize;

use super::model::{Snapshot, Suite};
use super::runner::{Battle, RunReport};
use ac_sim::game::util::panics::panic_message;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pair {
    pub patch_id: String,
    pub scenario_id: String,
    pub targeted: bool,
    pub seed: i64,
    pub baseline: RunReport,
    pub candidate: RunReport,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchReport {
    pub schema_version: u32,
    pub code_revision: String,
    pub engine_source_hash: String,
    pub snapshot_hash: String,
    pub snapshot_source: String,
    pub suite: Suite,
    pub limitations: Vec<String>,
    pub pairs: Vec<Pair>,
}

pub fn run(snapshot: &Snapshot, suite: &Suite, output: &Path) -> Result<BatchReport> {
    suite.validate(snapshot)?;
    fs::create_dir_all(output)?;
    let mut pairs = Vec::new();
    let mut coverage: BTreeMap<String, usize> = BTreeMap::new();
    for patch in &suite.patches {
        for scenario in &suite.scenarios {
            for &seed in &suite.seeds {
                let targeted = patch.scenarios.contains(&scenario.id);
                let record = targeted
                    && patch.scenarios.first() == Some(&scenario.id)
                    && suite.seeds.first() == Some(&seed);
                let execute = |candidate| -> Result<RunReport> {
                    let result = catch_unwind(AssertUnwindSafe(|| -> Result<RunReport> {
                        let mut battle =
                            Battle::new(snapshot, scenario.clone(), candidate, seed, false)?;
                        while !battle.finished() {
                            battle.step()?;
                        }
                        Ok(battle.report(record))
                    }));
                    result.map_err(|p| {
                        anyhow::anyhow!(
                            "{} / {} / {}: {}",
                            patch.id,
                            scenario.id,
                            seed,
                            panic_message(p.as_ref())
                        )
                    })?
                };
                let baseline = execute(None)?;
                let candidate = execute(Some(patch))?;
                for key in patch.overrides.keys() {
                    if candidate.parameter_reads.contains_key(key) {
                        *coverage.entry(key.clone()).or_default() += 1;
                    }
                }
                pairs.push(Pair {
                    patch_id: patch.id.clone(),
                    scenario_id: scenario.id.clone(),
                    targeted,
                    seed,
                    baseline,
                    candidate,
                });
            }
        }
    }
    for patch in &suite.patches {
        for key in patch.overrides.keys() {
            ensure!(
                coverage.contains_key(key),
                "override was never exercised: {key}"
            );
        }
    }
    let report = BatchReport {
        schema_version: 1,
        code_revision: env!("AC_BASE_REVISION").into(),
        engine_source_hash: super::model::engine_source_hash(),
        snapshot_hash: snapshot.hash()?,
        snapshot_source: snapshot.source.clone(),
        suite: suite.clone(),
        limitations: vec![
            "저장된 콘텐츠 스냅샷의 단위 전투 실험이며 현재 운영 DB와 다를 수 있습니다.".into(),
            "초기 배치 병력은 무료 fixture입니다. manaSpent는 실제 시전만 포함합니다.".into(),
            "덱·손패·드로우·fever·전체 경기 승률·재미는 평가하지 않습니다.".into(),
            "누적 피해·회복은 미측정입니다. HP 적분은 피해량이나 회복량이 아닙니다.".into(),
            "removedTick은 전장 이탈 시점이며 전투 사망과 자연 소멸을 구분하지 않습니다.".into(),
            "live는 LeftPlayer 예약 시전을 끄며 batch와 입력 조건이 다릅니다.".into(),
        ],
        pairs,
    };
    fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    let mut csv = String::from(
        "patch,scenario,targeted,seed,baseline_tick,candidate_tick,baseline_left_hp,candidate_left_hp,baseline_right_hp,candidate_right_hp,baseline_left_unit_hp,candidate_left_unit_hp,baseline_left_mana_spent,candidate_left_mana_spent,baseline_failed_casts,candidate_failed_casts,baseline_left_hp_seconds,candidate_left_hp_seconds\n",
    );
    for pair in &report.pairs {
        let b = &pair.baseline;
        let c = &pair.candidate;
        let hp_seconds = |r: &RunReport| {
            r.bodies
                .iter()
                .filter(|b| b.side == ac_sim::game::dto::Master::LeftPlayer)
                .map(|b| b.hp_seconds)
                .sum::<f64>()
        };
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.2},{:.2}\n",
            pair.patch_id,
            pair.scenario_id,
            pair.targeted,
            pair.seed,
            b.tick,
            c.tick,
            b.metrics.player_hp[0],
            c.metrics.player_hp[0],
            b.metrics.player_hp[1],
            c.metrics.player_hp[1],
            b.metrics.unit_hp[0],
            c.metrics.unit_hp[0],
            b.metrics.mana_spent[0],
            c.metrics.mana_spent[0],
            b.casts.iter().filter(|c| !c.success).count(),
            c.casts.iter().filter(|c| !c.success).count(),
            hp_seconds(b),
            hp_seconds(c)
        ));
    }
    fs::write(output.join("summary.csv"), csv)?;
    for pair in &report.pairs {
        if pair.baseline.frames.is_empty() {
            continue;
        }
        for (variant, run) in [("baseline", &pair.baseline), ("candidate", &pair.candidate)] {
            let replay = serde_json::json!({"snapshotHash": report.snapshot_hash, "source": report.snapshot_source,
                "codeRevision": report.code_revision, "engineSourceHash": report.engine_source_hash,
                "humanLeft": false, "report": run});
            fs::write(
                output.join(format!("{}-{variant}.json", pair.patch_id)),
                serde_json::to_vec(&replay)?,
            )?;
        }
    }
    Ok(report)
}
