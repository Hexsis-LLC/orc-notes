# syntax=docker/dockerfile:1
#
# The Orc Notes sync service, `orcnotes-sync`. Build it from the repository
# root, as docker-compose.yml beside this file does:
#
#   docker build -f deploy/sync/Dockerfile -t orcnotes-sync .
#
# docs/operations/sync-service.md says how to deploy it.

# Stage 1: a static binary. Rust on Alpine links against musl, statically.
# The image's toolchain builds it: Dockerfile.dockerignore leaves out
# rust-toolchain.toml, so the build doesn't download the pinned toolchain.
FROM rust:1.100-alpine3.24 AS build
RUN apk add --no-cache gcc musl-dev
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p orcnotes-sync-server --bin orcnotes-sync \
 && mkdir -p /out/data \
 && cp target/release/orcnotes-sync /out/orcnotes-sync

# Stage 2: only the binary, on an image with no shell or package manager,
# running as distroless's non-root user, 65532.
FROM gcr.io/distroless/static-debian13:nonroot
COPY --from=build /out/orcnotes-sync /orcnotes-sync
COPY --from=build --chown=65532:65532 /out/data /data
USER 65532:65532
ENV ORCNOTES_SYNC_DATA_DIR=/data \
    ORCNOTES_SYNC_PORT=8080
EXPOSE 8080
VOLUME /data
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
  CMD ["/orcnotes-sync", "healthcheck"]
ENTRYPOINT ["/orcnotes-sync"]
CMD ["serve"]
