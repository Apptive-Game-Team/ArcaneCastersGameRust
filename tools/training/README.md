# 탐색 학습 엔진

`ac-search-selfplay`는 `ac-sim`의 실제 PVP loop를 호출하는 연구용 JSON Lines 실행기입니다.
서버와 DB를 띄우지 않습니다. 기존 bot의 `training/grid_bridge`를 이 저장소로 가져와
검증 가능한 상태 분기 API를 추가했습니다. 원본은 bot `dd0b50e`입니다.

## 빌드와 실행

game-rust 루트에서 실행합니다. Windows와 Linux의 바이너리 확장자만 다릅니다.

```sh
cargo build --release --locked --manifest-path tools/training/Cargo.toml --target-dir target/search
target/search/release/ac-search-selfplay <public-training-data.json>
```

Windows에서는 `target/search/release/ac-search-selfplay.exe`를 사용합니다.
학습 데이터의 `server_revision`은 기준 엔진 `aa929c8079bf09ad62960eb0b07d4628f98d0284`여야 합니다.
현재 서버의 최신 revision을 자동으로 호환 처리하지 않습니다. 데이터·binary SHA-256은
학습 manifest가 별도로 고정합니다. 격자는 18×10, 결정 간격은 20 Hz의 10 tick입니다.

## API

각 요청은 JSON 한 줄이며 응답도 한 줄입니다.

| 요청 | 결과 |
|---|---|
| `{"cmd":"audit"}` | 엔진 기준 revision, 탐색 계약, 결정 간격 |
| `{"cmd":"reset","scenario":0,"seed":42}` | 양쪽 관측, 합법 마스크, 초기 상태 |
| `{"cmd":"observe"}` | 진행 중인 상태를 변경하지 않고 반환 |
| `{"cmd":"step","action":0,"opponent_action":0}` | 양쪽 행동을 적용한 실제 다음 상태 |
| `{"cmd":"branch","actions":[[0,0],[0,0]]}` | 원래 상태에서 분기한 각 다음 상태와 원래 `root` |
| `{"cmd":"close"}` | 프로세스 종료 |

행동 0은 대기입니다. 행동은 적용 전 같은 상태의 마스크로 검사합니다.
불법 행동, 없는 scenario, 8단계 초과 분기는 `{"error":"..."}`로 거부하고
진행 중인 상태를 보존합니다. 시뮬레이션 내부 panic은 실패로 종료합니다.

분기는 원래 seed와 양쪽 행동 이력으로 새 엔진을 구성합니다. 초기 관측, 각 전이의
fingerprint, 분기 시작점의 전체 관측이 일치해야 진행합니다. 따라서 `Rc` 참조,
타이머와 콜백을 얕게 복사하지 않습니다. 내부 메모리 전체의 snapshot 직렬화는
구현하지 않았으며, 긴 경기에서는 이력 재실행 비용이 큽니다.

분기는 실제 상대 손패·덱 순서·RNG를 보존하는 **full-state oracle 연구용**입니다.
각 신경망에는 자기 진영 관측만 전달해도 탐색 표적은 숨겨진 정보의 영향을 받습니다.
숨겨진 상태 샘플링과 공개 이력 검증을 추가하기 전까지 서비스 봇에 사용하지 않습니다.

## 검증

fixture는 Git에 넣지 않는 공개 정적 학습 데이터입니다.

```sh
cargo fmt --manifest-path tools/training/Cargo.toml --check
cargo clippy --locked --manifest-path tools/training/Cargo.toml --target-dir target/search --all-targets -- -D warnings
AC_RULE_DATA=/path/to/public-training-data.json cargo test --release --locked --manifest-path tools/training/Cargo.toml --target-dir target/search -- --ignored
```

PowerShell에서는 마지막 명령 전에 `$env:AC_RULE_DATA = 'C:/path/to/public-training-data.json'`을
설정합니다. fixture가 필요한 테스트 5개는 기본 실행에서 명시적으로 ignored이며,
위 명령으로 실행해야 실제 엔진 검증입니다. Grassland·River, 양쪽 진영, 마스크,
공개 관측, 입력 적용 순서, 분기 반복 결과, 실제 다음 상태와의 일치, 이력 변조 거부를 검사합니다.

현재 Windows 검증에서 도구의 테스트 5개와 `ac-sim`·`ac-protocol` 검사는 통과했습니다.
워크스페이스 전체 검사는 변경하지 않은 서버의 `matches_java_instant_to_string`과
`a_closed_port_is_an_io_failure`에서 실패했습니다. 각각 Windows 나노초 정밀도와
닫힌 포트의 timeout/연결 실패 분류 차이입니다. 전체 통과로 보고하지 않습니다.
