# ArcaneCastersGameRust

Rust port of the ArcaneCasters game server. It speaks the same HTTP, STOMP and
database contracts as the Java server (`ArcaneCastersGame`), so the lobby can
run both side by side.

See `AGENTS.md` for the crate layout and the porting rules.

```bash
cargo test --workspace
cargo run -p ac-game-server --bin ac-game
```
