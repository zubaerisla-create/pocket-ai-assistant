FROM rust:1.99.1-slim-trixie AS build
WORKDIR /src
COPY services/api/Cargo.toml services/api/Cargo.lock ./
COPY services/api/crates crates
COPY services/api/migrations migrations
COPY services/api/.sqlx .sqlx
ENV SQLX_OFFLINE=true
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin server && cp target/release/server /server

FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
RUN useradd --system --uid 10001 --no-create-home app
COPY --from=build /server /usr/local/bin/server
USER 10001
EXPOSE 8000
ENTRYPOINT ["server"]
CMD ["serve"]
