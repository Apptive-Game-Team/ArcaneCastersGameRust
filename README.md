# ArcaneCasters Game Server

![Rust](https://img.shields.io/badge/Rust-1.85%2B-A34624?style=flat-square&logo=rust&logoColor=white) ![Axum](https://img.shields.io/badge/Axum-0.8-222222?style=flat-square) ![PostgreSQL](https://img.shields.io/badge/PostgreSQL-4169E1?style=flat-square&logo=postgresql&logoColor=white) ![WebSocket](https://img.shields.io/badge/WebSocket-STOMP-7357C8?style=flat-square)

**ArcaneCasters**의 실시간 전투 서버입니다. 플레이어가 마법을 시전하면 서버가 투사체의 이동과 충돌을 계산하고 전투 결과를 각 플레이어에게 전송합니다.

[전체 프로젝트](https://github.com/Apptive-Game-Team/ArcaneCasters) · [게임 플레이](https://theevilent.itch.io/arcane-casters) · [아키텍처](#시스템-아키텍처) · [핵심 설계](#핵심-설계) · [시작하기](#시작하기) · [테스트](#테스트)

## 시스템 아키텍처

```mermaid
flowchart TB
    Website[Website] --> Client[Unity Client]
    Client -->|인증| Account[Account Server]
    Client -->|매칭| Lobby[Lobby Server]
    Client <-->|WebSocket · STOMP| Game[Game Server]
    Lobby <-->|HTTP| Game
    Lobby --> Redis[(Redis)]
    Lobby --> DB[(PostgreSQL)]
    Game --> DB
    Admin[Admin Server] --> DB
    Admin -->|캐시 무효화| Game
    style Game fill:#7357C8,stroke:#B9A4FF,color:#FFFFFF,stroke-width:3px
```

로비 서버가 경기를 만들고 접속 주소를 알려주면 Unity 클라이언트가 게임 서버에 직접 연결합니다. 경기가 끝나면 게임 서버가 로비 서버에 종료 사실을 알립니다.

## 주요 기능

| 기능 | 서버가 처리하는 작업 |
| --- | --- |
| 전투 시뮬레이션 | 오브젝트 이동, 물리 연산, 충돌 판정 |
| 마법 | 시전 요청 처리, 투사체 생성, 상태 효과 적용 |
| 실시간 동기화 | 플레이어 입력 수신, 프레임과 스냅샷 전송 |
| 모험 | 시나리오 진행, 웨이브와 보스 전투 처리 |
| 봇 AI | 전투 상황에 따른 마법 선택과 시전 |
| 세션 관리 | 경기 생성, 플레이어 접속 관리, 경기 종료 처리 |

## 핵심 설계

### 전투 시뮬레이션과 서버의 분리

전투 규칙은 [`ac-sim`](crates/sim)에 모았습니다. 서버가 덱과 마법 설정을 읽어 시뮬레이션에 전달하므로 네트워크나 데이터베이스 없이도 전투를 재현할 수 있습니다.

```mermaid
flowchart TB
    Server["ac-game-server<br/>HTTP · WebSocket · Session"]
    Server --> Sim["ac-sim<br/>Combat Simulation"]
    Server --> Data["ac-data<br/>Database Access"]
    Server --> Protocol["ac-protocol<br/>DTO · STOMP"]
    style Sim fill:#7357C8,stroke:#B9A4FF,color:#FFFFFF,stroke-width:3px
```

### 전투 상태 동기화

게임 서버는 첫 프레임에 전체 전투 상태와 틱 레이트를 보냅니다. 이후에는 게임 시간으로 약 0.5초마다 전체 스냅샷을 보냅니다. [게임 루프](crates/sim/src/game/service/game_loop.rs)는 경기별 틱 레이트에 맞춰 전송 간격을 계산합니다.

| 틱 레이트 | 스냅샷 전송 간격 |
| ---: | ---: |
| 20 Hz | 10프레임 |
| 60 Hz | 30프레임 |
| 120 Hz | 60프레임 |

### Java에서 Rust로 이전

기존 Java 서버의 HTTP API, STOMP 메시지 형식, 데이터베이스 구조를 유지해 로비 서버가 두 버전의 게임 서버와 통신할 수 있게 했습니다. [비교 도구](tools/parity)로 두 구현의 마법 미리보기 결과와 DTO의 JSON 출력을 대조할 수 있습니다.

## 프로젝트 구조

```text
ArcaneCastersGameRust/
├── crates/
│   ├── sim/          # 전투 시뮬레이션
│   ├── protocol/     # DTO 및 STOMP 코덱
│   ├── data/         # PostgreSQL 데이터 접근
│   └── server/       # HTTP, WebSocket 및 세션 관리
├── tools/
│   ├── parity/       # Java와 Rust의 실행 결과 비교
│   └── smoke/        # 스모크 테스트
└── Cargo.toml
```

## 시작하기

Rust 1.85 이상을 설치하고 PostgreSQL과 계정 서버를 준비합니다. 저장소 루트의 `.env` 또는 환경 변수에 [서버 설정](crates/server/src/config/application_properties.rs)을 입력합니다.

| 용도 | 환경 변수 |
| --- | --- |
| PostgreSQL 연결 | `DATABASE_URL` (JDBC 형식), `DATABASE_USER`, `DATABASE_PW` |
| 게임 서버 접속 주소 | `PROTOCOL`, `DOMAIN`, `EXTERNAL_PORT` |
| 계정 서버 연결 | `ACCOUNT_SERVER_URL` |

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
