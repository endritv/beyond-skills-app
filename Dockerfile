FROM rust:1.100-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs skills.json ./
COPY src/ src/
COPY migrations/ migrations/
COPY web/ web/
COPY seeds/ seeds/
RUN --mount=type=cache,id=switchyard-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=switchyard-release,target=/src/target \
    cargo build --locked --release --bin switchyard && cp target/release/switchyard /switchyard

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home switchyard
COPY --from=build /switchyard /usr/local/bin/switchyard
USER switchyard
EXPOSE 3000
ENTRYPOINT ["/usr/local/bin/switchyard"]
