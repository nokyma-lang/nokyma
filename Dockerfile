# syntax=docker/dockerfile:1
# ==============================================================================
# Stage 1: Optimized Cargo Workspace build (nokymac + 11 zero-dependency stdlib crates)
# ==============================================================================
FROM rust:1-slim-bookworm AS builder

WORKDIR /usr/src/nokymac
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY src ./src

RUN cargo build --release --locked -p nokymac

# ==============================================================================
# Stage 2: Minimal non-root runtime with native PG/Mongo drivers
# ==============================================================================
FROM debian:bookworm-slim AS runtime

RUN useradd --create-home --uid 10001 nokyma
WORKDIR /app

COPY --from=builder /usr/src/nokymac/target/release/nokymac /usr/local/bin/nokymac
COPY demo ./demo

RUN chown -R nokyma:nokyma /app
USER nokyma

EXPOSE 8080
ENTRYPOINT ["nokymac"]
CMD ["run", "demo/pet_shop/server.nk"]
