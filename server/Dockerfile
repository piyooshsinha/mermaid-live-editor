# Build the Rust server and the frontend, then ship one small runtime image.
# Two build stages so neither toolchain ends up in the final layer.

FROM rust:1.98-bookworm AS server-build
WORKDIR /build
# Cap compiler parallelism. The target machine runs dozens of other containers
# with little headroom, and an unbounded rustc fan-out there exhausted memory
# and took the host's SSH down with it. Raise on a machine with room to spare.
ARG CARGO_BUILD_JOBS=2
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}
# Dependencies first: they change far less often than our source, so this
# layer stays cached across ordinary code edits.
COPY server/Cargo.toml server/Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release && rm -rf src
COPY server/src ./src
COPY server/migrations ./migrations
# Touch so cargo rebuilds main rather than trusting the stub's timestamp.
RUN touch src/main.rs && cargo build --release

FROM node:24-bookworm-slim AS web-build
WORKDIR /build
RUN corepack enable pnpm
COPY package.json pnpm-lock.yaml ./
# --ignore-scripts because postinstall runs `husky install`, which needs a .git
# directory that is deliberately not in the build context. The one step of
# postinstall the build actually needs is svelte-kit sync, run explicitly below.
RUN pnpm install --frozen-lockfile --ignore-scripts
COPY . .
RUN pnpm exec svelte-kit sync
ARG MERMAID_IS_ENABLED_MERMAID_CHART_LINKS=false
# Starting server URL and model for the OpenAI-compatible AI provider.
ARG MERMAID_AI_BASE_URL=
ARG MERMAID_AI_MODEL=
RUN pnpm build

FROM debian:bookworm-slim AS runtime
# ca-certificates for outbound TLS (BYOK AI providers called from the server,
# if ever proxied); the binary itself is otherwise self-contained.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
# Unprivileged: nothing here needs root.
RUN useradd --system --create-home --uid 10001 mermaid
WORKDIR /app
COPY --from=server-build /build/target/release/mermaid-server /usr/local/bin/mermaid-server
COPY --from=web-build /build/docs /app/web
RUN mkdir -p /app/data && chown -R mermaid:mermaid /app
USER mermaid

ENV WEB_ROOT=/app/web \
    DATABASE_URL=sqlite:///app/data/mermaid.db \
    PORT=8080
EXPOSE 8080
# Compose health-checks this; it is also handy for `docker inspect`.
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s \
    CMD ["/usr/local/bin/mermaid-server", "--health"] 
CMD ["mermaid-server"]
