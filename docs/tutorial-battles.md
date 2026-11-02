# 세력별 튜토리얼 전투

Java `game`의 `199ba1fb`, `1c37c3a5`, `7d42cac1`에 추가된 튜토리얼을
`crates/server/src/tutorial`과 `crates/protocol/src/tutorial.rs`로 옮겼다.

## API와 진행

- `POST /api/server/tutorial/battles`: `WORDONLINE_SERVER` 권한으로
  `{ownerId,faction,requestId}`를 보내고 `{battleId,ownerId,faction,server,expiresAt}`를 받는다.
- `GET /api/tutorial/battles/{id}/state?afterFrame=N`: 인증된 소유자가 상태,
  최근 프레임과 전체 snapshot을 조회한다.
- `POST /api/tutorial/battles/{id}/command`: `{commandId,revision,action,magic,position}`를
  보낸다. `action`은 `CAST`, `NEXT`, `RETRY`다.
- `DELETE /api/tutorial/battles/{id}`: 소유자의 전투와 객체를 정리한다.

`HELL`, `NATURE` 모두 `shot → meteor → tornado → anti_air → formation → explosion → final`
순서로 진행한다. 적 구성, 허용 마법, 골렘 피격 후 무리 해금, 마지막 세 차례의 적 무리,
120초 제한과 재시도 조건은 Java와 같다. 전투 수치와 피해·사망·소환 처리는 production
마법과 prefab, component, physics 시스템을 사용한다.

## 스레드와 시간

각 전투는 전용 스레드에서 `Rc<GameContext>`를 생성한다. HTTP 요청은 최대 32개를
대기시킬 수 있는 채널로 전달하며 전투 스레드에서 순서대로 처리한다. 대기열이 가득 차면
429를 반환한다. 정상 `SessionService`나 `GameLoop`에는 등록하지 않는다.
`ResultChecker`에 필요한 `SessionObject`는 전송을 버리는 sink만 가지며 전적, MMR,
계정 상태, 퀘스트, 보상과 연결하지 않는다.

조회와 명령을 처리할 때 단조시계의 실제 경과 시간만 20Hz로 진행한다. 한 요청에서 최대
0.5초를 처리하며 첫 시전 전과 구간 성공 후에는 시간을 멈춘다. `frame`은 전송 순번이고
`tick`은 현재 구간의 simulation tick이다. 시전 직후 capture는 `frame`만 증가시킨다.
구간 교체와 재시도는 `tick`을 0으로 되돌리고 `frame`은 유지한다.

성공한 명령 ID와 payload는 전투 종료까지 보존한다. 같은 명령은 다시 실행하지 않고,
같은 ID에 다른 payload를 보내거나 지난 revision을 보내면 409를 반환한다. 구간 종료
직후 도착한 추가 시전도 409다. 소유권 오류는 403, 없는 전투는 404, 만료·종료는 410,
잘못된 마법·좌표·사거리·마나는 400이다. 튜토리얼 오류는 `{message}` JSON으로 원래
상태 코드를 보존한다.

## 제한과 정리

기본 제한은 전투 64개, 전투당 객체 256개, 수명 20분이다.
`TUTORIAL_MAX_BATTLES`, `TUTORIAL_MAX_OBJECTS`, `TUTORIAL_LIFETIME`으로 설정한다.
앞의 두 값은 0이면 기본값을 쓰고 객체 상한은 32 이상이어야 한다. 수명은 양수여야 한다.
`TUTORIAL_MAXBATTLES`, `TUTORIAL_MAXOBJECTS`도 Java의 relaxed binding처럼 허용한다.

사용자당 전투 하나를 재사용한다. 명령 기록은 1,024개, 프레임 기록은 100개와 UTF-16
문자 기준 약 1MB로 제한한다. 만료된 전투는 전투 스레드가 종료하고 서비스가 60초마다
제거한다. 서버 종료 시에도 모든 전투를 정리한다. 구간 교체와 종료에서는 `discard`로
객체를 제거해 사망 소환물을 만들지 않는다.

## 검증

`tutorial_battle/tests.rs`는 Java의 `src/test/resources/tutorial-parameters.json`을
그대로 복사한 fixture와 production 마법·prefab으로 두 세력의 전체 구간을 진행한다.
허공 시전, 금지 마법·좌표·사거리, 마나 소모, 중복 명령, 단계 건너뛰기, 시계와 프레임,
늦은 시전, 실패 후 재시도를 검사한다.

`crates/server/tests/tutorial.rs`는 실제 HTTP 라우터와 테스트 JWT로 서버 생성 권한,
소유권, 오류 상태와 응답, 전투 재사용·상한·만료·정리 및 일반 세션 저장 경로의 격리를
검사한다. 실제 Lobby와 Unity를 연결한 E2E는 별도 실행이 필요하다.
