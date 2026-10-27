# 매칭 봇의 모델 추론 연결

로비가 선택한 기존 음수 봇 ID에 모델을 할당합니다. 로비 API와 DB `brain_type`을 바꾸지 않습니다. 활성화된 일반 봇만 대상이며 hospitality 봇은 기존 동작을 유지합니다. `LEARNED_BOT_CONFIG`가 없으면 이 기능은 꺼져 있습니다.

```mermaid
sequenceDiagram
  participant L as 로비
  participant G as Rust 게임 서버
  participant M as 상주 모델 서비스
  L->>G: 기존 매칭 요청과 봇 ID
  G->>G: ID의 고정 모델 descriptor 선택
  loop 경기 중
    G->>G: 공개 관측과 현재 합법 격자 생성
    G-->>M: 별도 worker에서 POST /infer
    M-->>G: request_id, frame, 모델 hash, 후보 index
    G->>G: 응답 검증 후 일반 입력 큐로 시전
  end
```

관측은 게임 루프에서 복사하고 HTTP는 전용 bounded worker pool에서 처리합니다. 상대의 패와 마나는 보내지 않습니다. 마법은 내부 `name`으로 찾아 현재 DB ID를 사용합니다. 신규 객체는 각각 공개 DTO로 전송하며, 모델이 모르는 마법이 자신의 패에 있거나 이름이 누락·중복되면 RULE을 사용합니다. 현재 지원 맵은 Grassland와 River입니다. 게임 규칙 변경 뒤의 승률이나 모델 품질까지 보장하는 호환성은 아닙니다.

## 설정

Bot 저장소의 `inference_bundle`이 만든 `game-config.json`을 사용합니다. `assignments`에 기존 활성 봇 ID를 넣습니다. 예를 들어 `{"-123":"candidate-v9-001"}`은 -123 봇만 해당 모델로 실행합니다. 예시 ID를 실제 DB에 만들거나 사람 ID를 사용하지 마세요.

| 환경 변수 | 기본값 | 의미 |
|---|---|---|
| `LEARNED_BOT_CONFIG` | 없음 | models와 assignments를 담은 파일 |
| `LEARNED_BOT_URL` | 필수 | 내부 서비스의 `/infer` URL |
| `LEARNED_BOT_TOKEN_FILE` | 없음 | 32자 이상 공유 토큰 파일 |
| `LEARNED_BOT_TOKEN` | 없음 | 파일이 없는 개발 환경의 토큰 대안 |
| `LEARNED_BOT_TIMEOUT_MS` | 300 | 연결·응답 전체 제한 |
| `LEARNED_BOT_MAX_AGE_MS` | 1000 | 관측 이후 행동의 유효 시간 |
| `LEARNED_BOT_INTERVAL_MS` | 500 | 봇 하나의 최소 요청 간격 |
| `LEARNED_BOT_WORKERS` | 2 | 서버 하나의 HTTP worker 수, 최대 8 |

설정은 시작 시 검증합니다. 잘못된 설정은 서버 시작을 실패시켜 배포 health check에서 차단합니다. 서비스 중단, queue 초과, HTTP 오류, 미지원 입력, 잘못되거나 늦은 응답은 경기 중 RULE로 전환합니다. 모델이 대기를 선택하면 다음 추론 주기까지 그 선택을 유지합니다. 봇 성격의 thinking time 뒤에도 유효 시간을 재검사하므로, thinking time이 max age보다 길면 모델 행동이 폐기됩니다. 해당 봇의 thinking time 또는 max age를 함께 조정하세요.

모델 결과의 행동 번호는 요청 때 합법이었던 후보만 허용합니다. request ID·frame·버전·체크포인트 SHA-256도 일치해야 합니다. 실제 시전 시점에는 기존 입력 처리기가 패·마나·거리·배치를 다시 검증합니다.

## 버전 교체와 경기 종료

모델 descriptor와 매핑은 서버 시작 때 고정합니다. 같은 버전의 체크포인트를 덮어쓰지 말고 새 버전을 등록한 뒤 새 게임 서버부터 할당하세요. 기존 게임 서버가 drain될 때까지 추론 서비스에 이전 버전도 유지합니다. 추론 서비스는 세션 상태를 저장하지 않으며 이전 관측은 각 봇 source에만 있습니다. 경기가 끝나면 source가 해제되고 남은 응답은 그 상태에만 기록되어 다른 경기에 전달되지 않습니다.

`bot_learned_requests_total{result="ok|failed"}`와 `bot_learned_fallback_total{reason="observation|queue|response"}`를 확인하세요. 정상 응답에는 대기 행동도 포함됩니다. 성공률·지연·CPU/RSS와 실제 시전 빈도를 dev의 제한된 봇으로 확인한 뒤 확대하세요. 가중치 파일과 검증된 강도의 모델은 이 서버 PR에 포함하지 않습니다.

## 모델이 없는 경우의 매칭

추론 서비스의 인증된 `GET /models`는 strict 로딩을 마친 모델 descriptor만 반환합니다. 게임 서버는 버전, checkpoint SHA-256, magic names, grid shape, protocol이 모두 설정과 일치하는 봇만 `GET /api/server/learned-bots`에 `{봇ID: 버전}`으로 반환합니다. 이 API는 `WORDONLINE_SERVER` 권한이 필요합니다. 연결 실패, timeout, 누락 모델, 계약 불일치는 빈 가용 목록으로 처리하며 성공 결과를 캐시하지 않습니다.

로비에도 동일한 `game-config.json`을 읽기 전용으로 연결하고 `LEARNED_BOT_CONFIG`를 지정해야 합니다. 로비는 준비되지 않은 모델 봇을 MMR 후보 수 제한 전에 제외하고, 지정 봇 매칭과 각 서버 배치 시에도 확인합니다. 구버전 게임 서버나 모델 설정이 없는 서버에는 해당 모델 봇을 배치하지 않습니다. 모델이 없는 동안에도 assignments를 지우지 마세요. 로비의 이 목록이 모델 봇과 일반 봇을 구분합니다.

게임 서버는 자동 봇 경기 후보에서도 준비되지 않은 모델 봇을 제외하며, 실제 세션 생성 직전에 다시 확인합니다. 기존 attempt ID의 재조회는 재검사로 진행 중 경기를 거부하지 않습니다. 마지막 검사 직후 장애가 나거나 경기 도중 서비스가 중단되면 기존 RULE fallback으로 이어갑니다. 서비스를 복구하면 다음 가용성 조회부터 신규 매칭이 다시 허용됩니다.

모델 서비스만 내리면 신규 모델 봇 매칭은 차단되고 진행 중인 봇은 RULE로 이어갑니다. 모델 봇을 일반 봇으로 되돌리는 롤백은 로비와 게임 서버 양쪽의 assignments를 함께 제거하고 게임 서버를 drain하는 방식입니다.

## 동시 경기 측정

`wordonline_loop_fps_mean`, `wordonline_loop_fps_p10`, `wordonline_loop_fps_min`은 watchdog sweep에서 마지막 완료 프레임과 진행 중인 프레임 중 느린 쪽으로 계산합니다. `wordonline_loop_sessions`, `wordonline_loop_stalled`(10초 이상), `wordonline_loop_reaped_total`을 함께 확인해야 세션이 사라진 뒤 FPS만 회복되는 상황을 구분할 수 있습니다.

`bot_learned_queue_seconds`와 `bot_learned_request_seconds`는 대기 시간과 worker 처리 시간의 분포입니다. `bot_learned_choices_total{action="cast|wait"}`는 검증된 모델 선택 수이며 실제 시전 성공 수는 아닙니다. 관측 계약 거부 원인은 `bot_learned_observation_rejected_total`에 고정된 reason으로 기록합니다. 대기만 고르는 checkpoint도 추론 부하는 만들지만 전투 강도와 시전 성공 검증을 대신하지 않습니다.
