# syntax=docker/dockerfile:1
# ==============================================================================
# Stage 1: Build the Nokyma compiler for the target platform.
# BuildKit selects the native Rust target from the requested image platform.
# ==============================================================================
FROM rust:1-slim-bookworm AS builder

WORKDIR /usr/src/nokymac
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY src ./src
COPY std ./std
COPY assets ./assets

RUN cargo build --release --locked -p nokymac

# ==============================================================================
# Stage 2: Minimal non-root runtime containing only the compiler.
# Showcase applications live in nokyma-examples; the web playground has its
# own repository. Keep this image independent from either project.
# ==============================================================================
FROM debian:bookworm-slim AS runtime

RUN useradd --create-home --uid 10001 nokyma

WORKDIR /workspace
COPY --from=builder /usr/src/nokymac/target/release/nokymac /usr/local/bin/nokymac

USER nokyma

ENTRYPOINT ["/usr/local/bin/nokymac"]
CMD ["version", "--json"]
