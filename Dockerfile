# syntax=docker/dockerfile:1

# Stage 1: dependency recipe. cargo-chef reduces the workspace to its manifests, so the
# dependency layer below is rebuilt only when Cargo.toml or Cargo.lock change.
FROM lukemathwalker/cargo-chef:0.1.78-rust-1.99-bookworm AS chef
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# Stage 2: build. The image's toolchain is used as is; rust-toolchain.toml stays out of the
# context (.dockerignore) so rustup does not download another one.
FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --locked --package ac-game-server --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked --package ac-game-server --bin ac-game

# Stage 3: runtime. The binary embeds its resources (include_str!), links only glibc and
# libgcc, and uses rustls; distroless cc carries those and the CA certificates.
FROM gcr.io/distroless/cc-debian12:nonroot
WORKDIR /app
COPY --from=builder /app/target/release/ac-game /app/ac-game
# PORT (game, HTTP and WebSocket) and MANAGEMENT_PORT (actuator) defaults
EXPOSE 7777 8081
ENTRYPOINT ["/app/ac-game"]
