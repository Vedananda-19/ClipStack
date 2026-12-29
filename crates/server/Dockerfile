# Build from the repository root: docker build -f crates/server/Dockerfile .
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# The desktop app is not needed here, and its system libraries are not installed.
RUN sed -i 's/, "src-tauri"//' Cargo.toml && cargo build --release -p clipstack-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 && rm -rf /var/lib/apt/lists/* && useradd -r clipstack
COPY --from=build /src/target/release/clipstack-server /usr/local/bin/
USER clipstack
ENV LISTEN=0.0.0.0:8787
EXPOSE 8787
CMD ["clipstack-server"]
