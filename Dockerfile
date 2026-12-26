FROM node:24-alpine AS frontend-builder

WORKDIR /cloud-web
COPY cloud-web/package*.json ./
RUN npm install --no-audit --no-fund
COPY cloud-web/ ./
RUN npm test && npm run build

FROM rust:1.98.1-alpine AS rust-builder

RUN apk add --no-cache musl-dev cargo-auditable

WORKDIR /src/cloud-backend
COPY cloud-backend/Cargo.toml cloud-backend/Cargo.lock ./
COPY cloud-backend/src ./src
RUN cargo auditable build --release --locked --bin smarthome-rust

FROM alpine:3.25 AS runtime

ARG OS_PATCH_RUN_ID=local
RUN echo "os-patch-run=${OS_PATCH_RUN_ID}" >/dev/null \
    && apk upgrade --no-cache \
    && apk add --no-cache ca-certificates curl mimalloc2 \
    && adduser -D -u 1001 appuser

WORKDIR /app
COPY --from=rust-builder /src/cloud-backend/target/release/smarthome-rust /usr/local/bin/smarthome-rust
COPY --from=frontend-builder /cloud-web/dist /app/public

ENV LD_PRELOAD=/usr/lib/libmimalloc.so.2 \
    PASSI_SMARTHOME_LISTEN=0.0.0.0:5091 \
    PASSI_SMARTHOME_WWWROOT=/app/public

USER appuser
EXPOSE 5091

HEALTHCHECK --interval=10s --timeout=5s --start-period=15s --retries=3 \
    CMD curl -fsS http://127.0.0.1:5091/health || exit 1

ENTRYPOINT ["/usr/local/bin/smarthome-rust"]
