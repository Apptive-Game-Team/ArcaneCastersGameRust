# 클라이언트 준비 확인 후 경기 시작

`startProtocolVersion: 1`로 생성한 세션은 loop 생존 여부와 전투 시작을 분리한다. 생성 응답의 `ready: true`는 접속 가능한 대기 세션이라는 뜻이다. 전투는 참가자의 준비 ACK와 3초 카운트다운 뒤 시작한다.

1. 로비는 생성 전에 `GET /api/server/game-sessions/start-protocol`로 지원 여부를 확인한다. 이 API는 서버 권한이 필요하다. 구버전 서버에는 준비 세션 생성 요청을 보내지 않는다.
2. 클라이언트는 매칭 정보를 받으면 GameScene을 열고 양쪽 플레이어 정보를 담은 준비 overlay로 화면을 덮는다. overlay 뒤에서 인증된 STOMP 연결을 열어 `/game/{sessionId}/start/{userId}`를 `start-sub`로 구독한다. 이 구독은 다른 사용자의 ID와 wildcard를 통한 상태 수신을 허용하지 않는다.
3. 서버가 발급한 `epoch`를 포함해 `/app/game/start/{sessionId}/{userId}`로 `connectionReady`를 보낸다. 양쪽 인간 참가자의 연결 준비 후 `phase: loadGame`을 받는다. 음수 ID의 봇은 준비를 기다리지 않는다. PVE는 인간 한 명만 기다린다.
4. 씬의 초기화와 개인 frame 구독이 끝나면 `sceneReady`를 보낸다.
5. 서버는 `phase: snapshot` 응답의 `snapshot`에 개인 `sync` DTO와 별도의 `snapshotToken`을 담는다. ACK 전에는 내용과 token을 고정해 재전송한다. 클라이언트는 카드와 월드 적용에 성공했을 때만 `startReady`에 이 token을 실어 보낸다.
6. loop thread가 양쪽 현재 연결의 ACK를 확인해 서버 카운트다운 3→2→1을 진행하고 `running`으로 한 번 전이한다. 카운트다운 중에 끊기면 연결과 snapshot을 다시 확인하고 3부터 다시 센다. 경기 시간과 통계 시간은 이때 시작한다. 이후 PVE 상태는 기존 `pveSync`로 복구한다.

예시 입력:

```json
{"type":"startReady","epoch":"서버가 발급한 연결 세대","snapshotToken":"적용한 snapshot의 UUID"}
```

준비 중에는 gameplay action, AI, 물리, 마나, 카드 뽑기, 경기 frame을 진행하지 않고 ping 미응답에 따른 봇 대체도 실행하지 않는다. watchdog 생존 tick은 유지한다. 최초 생성 뒤 **180초**의 절대 제한은 재연결로 연장하지 않는다. 준비 timeout이나 취소는 `Abandoned`로 기록하고 사용자와 로비 상태를 정리한다. MMR, 승수, 일반 경기 결과, PVE 완료는 갱신하지 않는다.

disconnect 또는 구독 해제는 해당 연결의 준비 상태를 무효화한다. 새 연결은 새 epoch와 snapshotToken으로 다시 확인한다. 이전 연결의 늦은 ACK나 disconnect는 새 연결에 적용되지 않는다. 이미 진행 중인 경기에 재접속하면 전투를 계속 진행하면서 현재 상태와 snapshot을 복구한다. gameplay 입력은 현재 연결의 snapshot 적용 뒤에만 허용한다.

클라이언트는 연결 시도당 **20초**, 준비 전체 **180초**, 경기 중 연결 복구 **30초**를 기다린다. frame 무응답 **5초**부터 재연결을 시도하며, 정상적인 준비 대기에 경기 중 무응답 판정을 적용하지 않는다. 서버의 ping 미응답 봇 대체 기준도 **30초**다.

로비의 HTTP `X-Game-Start-Protocol: 1`을 ticket과 친선전 초대에 보존한다. 양쪽 지원 버전의 최솟값으로 협상하며, practice와 PVE는 요청한 인간의 버전을 사용한다. 생성 응답, 매칭 응답, 복구 정보에 협상 결과를 보존한다. 구버전·혼합 클라이언트와 local/debug/bot-only 경로는 기존 시작 절차를 유지한다. 배포 순서는 Rust 서버 → 로비 → 클라이언트다.
