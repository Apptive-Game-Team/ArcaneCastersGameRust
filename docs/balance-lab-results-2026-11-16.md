# 2026-11-16 밸런스 후보 5개 대조 실험

콘텐츠: content snapshot 2026-11-04T23:26:08.692068+09:00

- Snapshot hash: `a3409f1cb34ebc5dcc759bdb44531652d76755b3ccda85678fdad1c669cda9ae`
- 기준 commit: `f0be9c155a0509f74272c83f4cd7389293f5a474`
- 실행기 source hash: `41acae4ba7fdc02eb13c5f33f40642dbb4c6b4f7cd73d8cfd62bec8f856a14ec`
- 실험: 270쌍, 총 540개 전투. 18개 조건 × seed 3개 × 후보 5개.
- 비대상 대조군: 213쌍 중 9쌍에서 전투 결과·상태 변화.

운영 수치를 변경하지 않았다. 아래 수치는 가설 검증용이며 최종 패치 채택을 뜻하지 않는다.

## 후보별 판단

- **나무 골렘 회복 30→20:** `tree-rock-4`, seed 0에서 40초 후 골렘 HP가 780→420으로 줄었다. 양쪽 모두 전열은 남았다. 과생장으로 만들어진 골렘에도 같은 회복 하향이 적용된다. 최초 대상 외의 과생장 준비·방해·둥지 조합 9쌍에서도 변화가 발견되어 단독 유닛 조정으로 확정하지 않는다.
- **용암 정령 HP 1750→1500:** 바위 골렘 2기를 상대하는 세 거리에서 제거 시각이 약 10초 빨라졌다. seed 0에서 거리 4의 제거 시각은 62.60→52.55초다. 초기 병력은 무료 fixture이며 동등 마나 교전이 아니므로 이 결과만으로 하향 필요성을 판단하지 않는다.
- **드래곤 화염 피해 30→40:** 물 슬라임 밀집 조건의 seed 0에서 기존 설정은 28.60초에 마스터 HP 0으로 종료됐고 수정안은 30초에 HP 790이 남았다. 분산 조건은 0→140, 불씨 조건은 양쪽 모두 1000이다. 소형 적의 처치 임계점 영향이 커서 우선 직접 플레이로 확인할 후보로 둔다.
- **회복 토템 회복 30→20:** 바위 전열 거리 4, seed 0에서 아군 골렘 제거 시각이 34.50→30.35초로 빨라졌다. 거리 6에서는 기존 골렘이 35초에 HP 85로 남지만 수정안에서는 34.10초에 제거됐다. 마스터 HP 차이는 없었으므로 전열 손실을 체감할 수 있는지 확인한다.
- **과생장 비용 20→25:** 시작 마나 35, 두 번째 시전 tick 25 조건에서 기존 설정은 진화에 성공하고 수정안은 마나 부족으로 실패했다. 둥지 후 tick 220에 시전하는 조건에서는 병력 결과가 같고 사용 마나만 35→40으로 늘었다. 고정된 예약 시전의 실패이며, 사람이 더 기다리는 운영까지 약해졌다고 단정하지 않는다.

## 구현 검증

- Rust `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` 통과.
- 신규 balance 통합 테스트 5개를 포함한 1,400개 테스트 통과. 기존 두 항목을 제외한 전체 workspace와 doctest 결과다.
- 전체 `cargo test`의 기존 실패 2개: `bot::llm::llm_http_client::tests::a_closed_port_is_an_io_failure`, `session::util::instant_format::tests::matches_java_instant_to_string`. 수정 전 `f0be9c1` worktree에서도 같은 실패를 재현했다. 각각 닫힌 포트의 Timeout/ConnectException 분류와 Windows 시간 정밀도 차이다.
- archived Java SQL fixture를 실제 경로로 지정한 `parameter_fixture` 테스트 통과. Java 코드는 수정하지 않았다.
- Unity 2022.3.34f1에서 로그인 없는 Play Mode, 실제 prefab 표시, 전장 클릭 시전, 마나 표시, 서버 일시정지, 수정안 재시작, 기록 저장·재생 검증 통과.
- 일반 `BuildScript.BuildWebGL`, 개발 `BuildScript.BuildDevWebGL` 모두 성공했다. 두 빌드의 dependency·packed asset guard가 Editor 전용 테스트 기능의 player 유입을 검사했다.
- `graphify update .`는 root에서 시도했으나 실행 파일이 설치되어 있지 않아 실행하지 못했다.

## 후보와 사전 평가 질문

- **나무 골렘 회복 30 → 20**: 전열 유지와 과생장 조합의 손실을 함께 확인한다. 지표: TreeGolem의 HP 적분·제거 시각, 양측 마스터 잔여 HP.
- **용암 정령 HP 1750 → 1500**: HP 하향이 바위 전열 상대 우위를 얼마나 줄이는가. 지표: MagmaSpirit 제거 시각·HP 적분, 마스터 잔여 HP.
- **드래곤 화염 피해 30 → 40**: 소형 무리 대응이 개선되는가. 지표: 적 생존 수·HP 적분, 왼쪽 마스터 잔여 HP.
- **회복 토템 회복 30 → 20**: 지원 효율 감소가 전열 유지에 미치는 영향. 지표: 왼쪽 RockGolem HP 적분·제거 시각, 양측 마스터 잔여 HP.
- **과생장 마나 20 → 25**: 준비형 조합의 비용 증가가 실제 시전에 미치는 영향. 지표: 시전 성공·실패, 사용·잔여 마나, 진화한 TreeGolem 수.

## 조건별 결과

아래는 seed 0의 예시다. 전체 seed와 실패한 시전은 report.json에 포함한다. HP 적분은 왼쪽 모든 병력의 합으로, 병력 구성이 다른 행끼리 효율을 비교하는 수치가 아니다.

| 후보 | 시나리오 | 종료 시각 기존→수정 | 마스터 HP 왼쪽:오른쪽 기존→수정 | 왼쪽 병력 HP 적분 기존→수정 | 왼쪽 사용 마나 기존→수정 |
|---|---|---|---|---|---|
| tree-heal | tree-rock-4 | 40.00→40.00초 | 1000:1000→1000:1000 | 39223→32905 | 0→0 |
| tree-heal | tree-rock-6 | 40.00→40.00초 | 1000:1000→1000:1000 | 39892→34265 | 0→0 |
| tree-heal | tree-rock-8 | 40.00→40.00초 | 1000:1000→1000:1000 | 41930→37818 | 0→0 |
| tree-heal | tree-fire | 35.00→35.00초 | 1000:750→1000:750 | 26651→23323 | 0→0 |
| tree-heal | tree-overgrowth | 40.00→40.00초 | 1000:1000→1000:1000 | 69089→65509 | 20→20 |
| tree-heal | direct-tree | 40.00→40.00초 | 1000:1000→1000:1000 | 35002→33069 | 35→35 |
| magma-hp | magma-rock-4 | 70.00→70.00초 | 950:1000→650:1000 | 58108→43470 | 0→0 |
| magma-hp | magma-rock-6 | 70.00→70.00초 | 1000:1000→850:1000 | 61763→46610 | 0→0 |
| magma-hp | magma-rock-8 | 70.00→70.00초 | 1000:1000→950:1000 | 65413→49738 | 0→0 |
| dragon-damage | tower-water-packed | 28.60→30.00초 | 0:1000→790:1000 | 188→188 | 35→35 |
| dragon-damage | tower-water-spread | 28.50→30.00초 | 0:1000→140:1000 | 196→196 | 35→35 |
| dragon-damage | tower-ember | 30.00→30.00초 | 1000:1000→1000:1000 | 3000→3000 | 35→35 |
| totem-heal | support-4 | 35.00→35.00초 | 1000:1000→1000:1000 | 21351→19391 | 30→30 |
| totem-heal | support-6 | 35.00→35.00초 | 1000:1000→1000:1000 | 25579→23627 | 30→30 |
| totem-heal | support-8 | 35.00→35.00초 | 1000:1000→1000:1000 | 24195→22614 | 30→30 |
| overgrowth-cost | tree-overgrowth | 40.00→40.00초 | 1000:1000→1000:1000 | 69089→69089 | 20→25 |
| overgrowth-cost | overgrowth-budget | 35.00→35.00초 | 1000:1000→900:1000 | 59105→928 | 40→25 |
| overgrowth-cost | overgrowth-interrupted | 35.00→35.00초 | 1000:350→1000:1000 | 56366→130 | 40→25 |
| overgrowth-cost | seed-nest-overgrowth | 40.00→40.00초 | 1000:1000→1000:1000 | 34688→34688 | 35→40 |

## 비대상 시나리오에서 발견된 영향

- `tree-heal` → `overgrowth-budget`: seed 3개에서 변화. 초기 대상 목록 밖의 관련 조합 영향이며 추가 검토 대상으로 남긴다.
- `tree-heal` → `overgrowth-interrupted`: seed 3개에서 변화. 초기 대상 목록 밖의 관련 조합 영향이며 추가 검토 대상으로 남긴다.
- `tree-heal` → `seed-nest-overgrowth`: seed 3개에서 변화. 초기 대상 목록 밖의 관련 조합 영향이며 추가 검토 대상으로 남긴다.

## 예약 시전 실패

- `overgrowth-cost` / `overgrowth-budget`: 기존 [tree_golem: insufficient mana], 수정 [overgrowth: insufficient mana, tree_golem: insufficient mana].
- `overgrowth-cost` / `overgrowth-interrupted`: 기존 [없음], 수정 [overgrowth: insufficient mana].

## 해석 범위

- 저장된 콘텐츠 스냅샷의 단위 전투 실험이며 현재 운영 DB와 다를 수 있습니다.
- 초기 배치 병력은 무료 fixture입니다. manaSpent는 실제 시전만 포함합니다.
- 덱·손패·드로우·fever·전체 경기 승률·재미는 평가하지 않습니다.
- 누적 피해·회복은 미측정입니다. HP 적분은 피해량이나 회복량이 아닙니다.
- removedTick은 전장 이탈 시점이며 전투 사망과 자연 소멸을 구분하지 않습니다.
- live는 LeftPlayer 예약 시전을 끄며 batch와 입력 조건이 다릅니다.
- seed 3개의 반복은 사람의 플레이 분포나 신뢰구간을 대표하지 않는다. 수치 조정의 최종 판단에는 직접 플레이가 필요하다.
