# syntax=docker/dockerfile:1
# ==============================================================================
# Stage 1: Compilación optimizada del Cargo Workspace Nokyma (nokymac + nokyma-playground)
# Cero bloat de dependencias (solo logos + serde en compilador, 0 deps en los 12 crates)
# ==============================================================================
FROM rust:1-slim-bookworm AS builder

WORKDIR /usr/src/nokymac
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY src ./src

RUN cargo build --release --locked -p nokymac -p nokyma-playground

# ==============================================================================
# Stage 2: Runtime mínimo sin privilegios (non-root) con drivers nativos PG/Mongo
# ==============================================================================
FROM debian:bookworm-slim AS runtime

RUN useradd --create-home --uid 10001 nokyma
WORKDIR /app

COPY --from=builder /usr/src/nokymac/target/release/nokymac /usr/local/bin/nokymac
COPY --from=builder /usr/src/nokymac/target/release/nokyma-playground /usr/local/bin/nokyma-playground
COPY demo ./demo

RUN chown -R nokyma:nokyma /app
USER nokyma

EXPOSE 8080 8090
ENTRYPOINT ["nokymac"]
CMD ["run", "demo/pet_shop/server.nk"]
