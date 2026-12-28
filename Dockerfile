# syntax=docker/dockerfile:1
FROM --platform=$BUILDPLATFORM node:24-bookworm-slim AS frontend
WORKDIR /src
COPY web/package*.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-bookworm AS builder
ARG TARGETARCH
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=projectmind-target-${TARGETARCH},sharing=locked,target=/src/target \
    cargo clean --release -p pmind-server -p pmind && \
    cargo build --locked --release --workspace && \
    cp target/release/pmind target/release/pmind-server /usr/local/bin/

FROM debian:bookworm-slim
COPY --from=builder /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
COPY --from=builder /usr/local/bin/pmind* /usr/local/bin/
COPY --from=frontend /src/dist /web
RUN install -d -m 0700 -o 65532 -g 65532 /var/lib/pmind
COPY --chmod=755 scripts/setup-code.sh /usr/local/bin/setup-code
USER 65532:65532
EXPOSE 8080
CMD ["pmind-server"]
