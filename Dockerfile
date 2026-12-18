FROM rust:1.86-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN useradd -m -u 10001 mcp2api
WORKDIR /home/mcp2api
COPY --from=build /app/target/release/mcp2api /usr/local/bin/mcp2api
USER mcp2api
ENV MCP2API_CONFIG=/home/mcp2api/config.json
ENTRYPOINT ["mcp2api"]
CMD ["--help"]
