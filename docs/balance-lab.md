# 로컬 밸런스 시나리오 실행과 Unity 직접 플레이

`ac-balance`는 DB·계정·전적·보상에 연결하지 않는 로컬 실험 실행기다. Rust 미리보기의 `PreviewParameters`, 프레임 DTO와 고정 시간 간격을 활용한다. 실제 prefab과 사망 효과를 사용하며 튜토리얼과 같은 사거리·배치·마나 검사를 적용한다.

## 실행

저장소 루트에서 다음 명령으로 실행한다.

```powershell
cargo run -p ac-game-server --bin ac-balance -- serve tools/balance/snapshot-2026-11-04.json tools/balance/suite.json
```

또는 `tools/balance/Start-BalanceLab.ps1`을 실행한다. cargo가 없으면 이 checkout의 `target/debug/ac-balance.exe`를 사용한다. 기본 주소는 `http://127.0.0.1:6211`이며 외부 인터페이스에는 bind하지 않는다. 환경 설정 파일을 읽지 않는다.

Unity client에서 `Tools > ArcaneCasters > Balance Test`를 열고 `테스트 전장 열기`를 누른다. 로그인은 필요 없다. 기존 GameScene에서 생성한 Editor 전장과 native prefab renderer를 사용한다. 생성 scene과 host assembly는 player build에서 제외한다.

- dropdown으로 시나리오를 선택한다.
- `기존값 적용 중` 버튼으로 baseline/candidate를 전환한다.
- 다음 수정안 버튼으로 5개 후보를 순환한다. 모든 후보를 모든 시나리오에 적용할 수 있으므로 관련 없는 조합에서는 변화가 없을 수 있다.
- 창의 추가 수정값 JSON에 `{"tree_golem.heal_amount":20}`처럼 입력한다. 수정안 모드의 다음 재시작에만 적용한다.
- `시작 / 계속`을 누르고 마법 아이콘을 선택한 뒤 전장을 클릭한다. 왼쪽 진영을 조작하며 오른쪽의 예약 시전은 유지한다. Tab은 패널을 숨기고 Escape 또는 우클릭은 마법 선택을 취소한다.
- `예약 시전 관전`을 선택하고 재시작하면 양쪽의 예약 시전을 자동으로 실행한다.
- 일시정지는 서버 tick을 멈춘다. 배속은 1/2/4배이며 simulation의 시간 간격은 유지한다.
- 현재 전투 기록을 저장하거나 batch가 생성한 `*-baseline.json`, `*-candidate.json`을 불러와 같은 native renderer로 재생한다.

## 시나리오와 수정안

`tools/balance/suite.json`은 18개 시나리오, 5개 후보와 seed 3개를 담는다. 생성 스크립트 `create_suite.py`에 사전 질문과 측정 지표가 있다. `fixtures`는 무료 초기 배치다. 비용 효율은 `casts`의 실제 마나 소비로만 판단한다. `casts.tick`은 20Hz simulation tick이다. live는 LeftPlayer 예약 시전을 제거하며 batch와 입력 조건이 다르다. 덱·손패·드로우는 구현하지 않는다.

`snapshot-2026-11-04.json`은 11월 4일 콘텐츠 조회 결과에서 수치와 마법 목록만 추출했다. 현재 운영값이라는 보장은 없다. `export_snapshot.py <content-snapshot.json> <output.json>`으로 같은 형식의 새 콘텐츠 조회 결과를 변환할 수 있다. 원본 조회나 운영 DB 쓰기는 하지 않는다.

## 일괄 비교

```powershell
cargo run -p ac-game-server --bin ac-balance -- batch tools/balance/snapshot-2026-11-04.json tools/balance/suite.json balance-results
```

후보 5개 × 전체 시나리오 18개 × seed 3개 = 270쌍, 총 540개 전투다. 관련 없는 시나리오도 대조군으로 실행한다. `report.json`은 전체 결과, `summary.csv`는 요약이다. 후보별 첫 관련 시나리오의 첫 seed에 대해 baseline/candidate 재생 파일도 저장한다. 실행 중 실패하면 오류로 종료하며 완성된 보고서로 표시하지 않는다.

결과에는 콘텐츠 hash, 기준 코드 revision, 실행기 source hash, seed, 시나리오, 실제 읽은 수치, 미사용 수정값, 시전 성공·실패, 사용 마나, 잔여 HP와 병력별 기록이 포함된다. 수정한 키가 전체 실험에서 한 번도 읽히지 않으면 batch는 실패한다.

`hpSeconds`는 tick 종료 HP를 적분한 값이며 누적 피해·회복이 아니다. `removedTick`은 제거 시점으로 전투 사망과 자연 소멸을 구분하지 않는다. 누적 피해·회복은 null로 미측정임을 표시한다. 마스터가 쓰러지면 종료하므로 baseline/candidate 종료 시각이 다를 수 있다. 개체 수가 많은 쪽의 HP 적분이 큰 것만으로 비용 효율이나 승률 우위를 판단하지 않는다.

## HTTP와 수명

`GET /catalog`, `POST /battles`, `GET/DELETE /battles/{id}`, `POST /battles/{id}/command`, `GET /battles/{id}/report`를 제공한다. create payload는 `scenarioId`, `patchId`, `seed`, `humanLeft`, optional `overrides`다. command의 action은 `cast`, `pause`, `speed`다.

전투는 하나만 유지한다. create는 준비가 끝난 뒤 이전 전투를 교체하고 새 UUID를 부여한다. 이전 ID 요청은 410이다. 요청 32개, 객체 512개, 시전 1,024개, 프레임 32MB, 시나리오 120초 상한을 둔다. 20분 idle 후 해제한다. HTTP는 전용 simulation thread로 명령을 전달하며 event loop에서 동기 대기하지 않는다. Unity는 실행 세대와 battle ID로 늦은 응답을 버리고 종료 시 요청을 취소한다.

## 검증

`cargo test -p ac-game-server --test balance_lab`은 seed 재현성, 수정값 격리, 시전 거부 시 마나 보존, 자동/직접 입력의 동일 실행 경로, live 예약 시전 제외와 HTTP pause/replacement/recovery를 검사한다.

Unity의 `BalanceLabValidation.Validate`는 실제 loopback 실행기를 사용해 로그인 없는 Play Mode 진입, production prefab 표시, 전장 클릭 시전, 마나 표시, 서버 일시정지, 수정안 전환, 기록 저장과 재생을 검사한다. 검증 capture는 `Logs/balance-live.jpg`, `Logs/balance-replay.jpg`에 저장한다.
