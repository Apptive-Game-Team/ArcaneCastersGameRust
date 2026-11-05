# 탐색 학습 엔진

`ac-search-selfplay`는 `ac-sim`의 실제 PVP loop를 호출하는 연구용 JSON Lines 실행기입니다.
서버와 DB를 띄우지 않습니다. 기존 bot의 `training/grid_bridge`를 이 저장소로 가져와
검증 가능한 상태 분기 API를 추가했습니다. 원본은 bot `dd0b50e`입니다.

## 빌드와 실행

game-rust 루트에서 실행합니다. Linux는 COW `fork` 분기를, Windows는 기존 이력 재실행을
사용합니다. 빠른 분기가 필요한 학습은 Linux 또는 WSL 엔진을 사용해야 합니다.

```sh
cargo build --release --locked --manifest-path tools/training/Cargo.toml --target-dir target/search-v2-linux
target/search-v2-linux/release/ac-search-selfplay <public-training-data.json>
```

Windows fallback은 `--target-dir target/search-v2`로 빌드하고
`target/search-v2/release/ac-search-selfplay.exe`를 사용합니다. 기존 `target/search`의
바이너리와 그 해시에 연결된 모델은 덮어쓰지 않습니다.
학습 데이터의 `server_revision`은 기준 엔진 `aa929c8079bf09ad62960eb0b07d4628f98d0284`여야 합니다.
현재 서버의 최신 revision을 자동으로 호환 처리하지 않습니다. 데이터·binary SHA-256은
학습 manifest가 별도로 고정합니다. 격자는 18×10, 결정 간격은 20 Hz의 10 tick입니다.

## API

각 요청은 JSON 한 줄이며 응답도 한 줄입니다.

| 요청 | 결과 |
|---|---|
| `{"cmd":"audit"}` | 엔진 기준 revision, 탐색 계약, 결정 간격 |
| `{"cmd":"reset","scenario":0,"seed":42}` | 양쪽 관측, 합법 마스크, 초기 상태와 Linux `root_token` |
| `{"cmd":"observe"}` | 진행 중인 상태를 변경하지 않고 반환 |
| `{"cmd":"step","action":0,"opponent_action":0}` | 양쪽 행동을 적용한 실제 다음 상태 |
| `{"cmd":"branch","root_token":1,"actions":[[0,0],[0,0]]}` | Linux에서 현재 토큰의 상태를 분기한 각 다음 상태 |
| `{"cmd":"close"}` | 프로세스 종료 |

행동 0은 대기입니다. 행동은 적용 전 같은 상태의 마스크로 검사합니다.
불법 행동, 없는 scenario, 8단계 초과 분기는 `{"error":"..."}`로 거부하고
진행 중인 상태를 보존합니다. Linux 토큰은 reset과 실제 step마다 바뀌는 opaque `u64`입니다.
클라이언트는 값을 계산하지 말고 가장 최근 관측의 토큰을 그대로 전달해야 합니다.
누락되거나 이전 상태의 토큰을 보낸 분기는 거부합니다.

Linux의 `audit`는 `search_protocol=fork-branch-v2`, `branch_backend=fork`를 반환합니다.
현재 프로세스를 COW로 복제한 자식에서 `Env::step`을 직접 호출합니다. 부모의 객체 그래프,
RNG·타이머·예약 효과·콜백이 그대로 보존되므로 전체 이력을 재실행하지 않습니다.
응답은 `root_token`, `states`, `replayed_steps=0`, `branch_backend=fork`이며 중복된
전체 `root` 관측은 전송하지 않습니다. 자식 관측에는 루트 토큰을 덧붙이지 않습니다.
`audit`와 분기 응답의 `observation_format=root-static-delta-v1`은 `states`의 각 진영에서
다음 8개 고정 필드를 생략했다는 뜻입니다: `candidates`, `terrain`, `magic_ids`, `scenario`,
`grid_shape`, `observation_schema`, `environment_version`, `seed`. 클라이언트는 같은
`root_token`의 전체 루트 관측에서 해당 진영의 고정 필드를 병합합니다. `mask`,
`policy_state`, `objects`, 보상·종료 등 동적 필드는 항상 전송합니다. reset/step/observe는
전체 관측을 유지하며, 분기 안에서는 고정 후보 JSON을 다시 만들지 않습니다.
IPC JSON 재파싱에는 `float_roundtrip`을 켜서 `f64`의 1 ULP 손실도 방지합니다.
`audit.engine_pid`는 WSL launcher가 아닌 실제 Linux 엔진의 PID입니다.

이 경로는 **단일 thread의 독립 오프라인 실행기 전용**입니다. `/proc/self/task`로 이를
확인하고 다중 thread이면 fork 전에 거부합니다. 서버·비동기 runtime에 이 함수를 넣지
않습니다. 모든 `RefCell` borrow가 끝난 입력 경계에서 호출하며, 자식은 전용 Unix socket으로
결과를 전송한 후 `_exit`하므로 부모 stdio와 `Rc` 그래프 destructor를 실행하지 않습니다.
자식 IPC의 read/write timeout은 10초, 응답 한도는 64 MiB입니다. 부모는 자식을 wait/reap하고
오류·timeout에서는 자신이 만든 PID만 종료합니다. Linux `PR_SET_PDEATHSIG`와 부모 PID 검사를
사용해 부모가 종료되거나 fork 직후 사망 경쟁이 생겼을 때도 자식을 종료합니다.

Windows의 `audit`는 `replay-branch-v1`, `branch_backend=replay`를 반환합니다. 이때 기존처럼
`branch` 요청에 토큰을 요구하지 않고 `root`를 포함한 응답을 보냅니다. seed와 행동 이력으로
새 엔진을 구성해 fingerprint와 전체 루트 관측을 검사하며, 긴 경기의 재실행 비용은 그대로입니다.

## Windows 학습기에서 WSL 엔진 호출

Linux 바이너리를 위 경로에 빌드한 뒤 bot 루트에서 공유 Windows venv를 사용할 수 있습니다.
`$data`, `$vocabulary`, `$relations`에는 기존 검증 artifact의 경로를 설정합니다.

```powershell
.venv/Scripts/python.exe training/train_search_v2.py --engine-platform wsl --wsl-distro Ubuntu --binary ../game-rust/target/search-v2-linux/release/ac-search-selfplay --data $data --vocabulary $vocabulary --relations $relations --output runs/search-v2-001 --seconds 300
```

이는 WSL 프로세스와 지속적인 stdin/stdout 연결을 만들며 매 행동마다 WSL을 재실행하지
않습니다. 클라이언트는 `fork-branch-v2`와 `root-static-delta-v1`을 검사해야 합니다.
기존 `replay-branch-v1` 학습기와 v2 엔진을 섞지 않습니다.

분기는 실제 상대 손패·덱 순서·RNG를 보존하는 **full-state oracle 연구용**입니다.
각 신경망에는 자기 진영 관측만 전달해도 탐색 표적은 숨겨진 정보의 영향을 받습니다.
숨겨진 상태 샘플링과 공개 이력 검증을 추가하기 전까지 서비스 봇에 사용하지 않습니다.

## 검증

fixture는 Git에 넣지 않는 공개 정적 학습 데이터입니다.

```sh
cargo fmt --manifest-path tools/training/Cargo.toml --check
cargo clippy --locked --manifest-path tools/training/Cargo.toml --target-dir target/search-v2-linux --all-targets -- -D warnings
cargo test --release --locked --manifest-path tools/training/Cargo.toml --target-dir target/search-v2-linux
AC_RULE_DATA=/path/to/public-training-data.json cargo test --release --locked --manifest-path tools/training/Cargo.toml --target-dir target/search-v2-linux -- --ignored
AC_SEARCH_BINARY="$PWD/target/search-v2-linux/release/ac-search-selfplay" AC_RULE_DATA=/path/to/public-training-data.json python3 tools/training/tests/test_fork_cli.py
```

PowerShell에서는 마지막 명령 전에 `$env:AC_RULE_DATA = 'C:/path/to/public-training-data.json'`을
설정합니다. fixture가 필요한 기존 replay 테스트 5개는 기본 실행에서 명시적으로 ignored입니다.
Linux의 Rust test harness는 다중 thread여서 단일 thread 거부 경로만 검사합니다. 실제 fork는
마지막 Python 통합 검사로 검증해야 합니다. 이 검사는 별도 실제 CLI에서 Grassland·River와
양쪽 진영, 소환·투사체가 있는 전투의 연속 상태, 반복·형제 분기, 여러 단계의 미래 상태,
토큰·오류·자식 회수·부모 사망 시 자식 종료를 검사합니다.

Linux 실제 CLI의 fork 통합 검사 3개, 다중 thread 호스트 거부 검사, Windows replay fallback
테스트 5개를 통과했습니다. fork 분기 비용은 다음 명령으로 이력 20/80/160단계에서
각각 동일한 depth-two 분기 4회씩 측정할 수 있습니다. 신경망 추론은 포함하지 않습니다.

```sh
python3 tools/training/tests/benchmark_fork.py --binary target/search-v2-linux/release/ac-search-selfplay --data "$AC_RULE_DATA" --output target/search-v2-linux/fork-benchmark.json
```

워크스페이스 전체 검사는 변경하지 않은 서버의 `matches_java_instant_to_string`과
`a_closed_port_is_an_io_failure`에서 실패했습니다. 각각 Windows 나노초 정밀도와
닫힌 포트의 timeout/연결 실패 분류 차이입니다. 전체 통과로 보고하지 않습니다.
