# ArcaneCasters Game Server

![Rust](https://img.shields.io/badge/Rust-1.85%2B-A34624?style=flat-square&logo=rust&logoColor=white) ![Axum](https://img.shields.io/badge/Axum-0.8-222222?style=flat-square) ![PostgreSQL](https://img.shields.io/badge/PostgreSQL-4169E1?style=flat-square&logo=postgresql&logoColor=white) ![WebSocket](https://img.shields.io/badge/WebSocket-STOMP-7357C8?style=flat-square)

**ArcaneCasters**의 실시간 전투 서버

[전체 프로젝트](https://github.com/Apptive-Game-Team/ArcaneCasters) · [게임 플레이](https://theevilent.itch.io/arcane-casters) · [아키텍처](#시스템-아키텍처) · [핵심 설계](#핵심-설계) · [시작하기](#시작하기) · [테스트](#테스트)

## 시스템 아키텍처

![Unity 클라이언트, 로비 서버, 게임 DB와 연결된 Rust 게임 서버](docs/architecture/game-system.svg)

- **경기 시작** — 로비에서 경기 생성 요청 → Unity 클라이언트가 게임 서버에 직접 접속
- **전투** — 마법 시전 입력 → 투사체 이동과 충돌 판정 → 플레이어별 전투 상태 전송
- **경기 종료** — 경기 기록 저장 및 [로비에 종료 알림](crates/server/src/lobby/client/lobby_session_client.rs)

## 핵심 설계

![ac-game-server가 사용하는 세 crate와 각 역할](docs/architecture/game-crates.svg)

- **[전투 시뮬레이션](crates/sim)** — 서버나 DB 연결 없이 마법, 봇 AI, 모험 시나리오 테스트
- **[상태 동기화](crates/sim/src/game/service/game_loop.rs)** — 첫 프레임에 틱 레이트와 전체 상태 전송, 이후 약 0.5초마다 스냅샷 전송
- **[Java 호환성 검증](tools/parity)** — 기존 Java 서버와 Rust 서버의 마법 미리보기 결과 및 DTO JSON 비교

## 시작하기

- **개발 환경** — Rust 1.85 이상, PostgreSQL, 계정 서버
- **[서버 설정](crates/server/src/config/application_properties.rs)** — 환경 변수 또는 저장소 루트의 `.env`

| 용도 | 환경 변수 |
| --- | --- |
| PostgreSQL | `DATABASE_URL` (JDBC 형식), `DATABASE_USER`, `DATABASE_PW` |
| 게임 서버 | `PROTOCOL`, `DOMAIN`, `EXTERNAL_PORT` |
| 계정 서버 | `ACCOUNT_SERVER_URL` |

```bash
cargo run -p ac-game-server --bin ac-game
```

## 테스트

```bash
# 전투 시뮬레이션
cargo test -p ac-sim

# 전체 워크스페이스
cargo test --workspace
```

---

**ArcaneCasters** · [Overview](https://github.com/Apptive-Game-Team/ArcaneCasters) · [Client](https://github.com/Apptive-Game-Team/ArcaneCastersClient) · **Game** · [Lobby](https://github.com/Apptive-Game-Team/ArcaneCastersLobby) · [Account](https://github.com/Apptive-Game-Team/AccountServer) · [Admin](https://github.com/Apptive-Game-Team/ArcaneCastersAdmin) · [Website](https://github.com/Apptive-Game-Team/theevilent) · [Database](https://github.com/Apptive-Game-Team/ArcaneCastersDatabase)
