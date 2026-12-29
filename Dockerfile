# The program to build: `ecomminux`, or `hello` for the sample project.
ARG BIN=ecomminux

FROM rust:1.100-slim-trixie AS build
ARG BIN
WORKDIR /src
COPY . .
# The caches keep downloads and compiled code between builds. They are not part of the image, so the
# program is copied out.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin "$BIN" && cp "target/release/$BIN" /app

FROM debian:trixie-slim
# Mount a volume at /files, or the files of the shop are lost with the container. The same for /logs, if you want the log of
# the scheduled jobs in a file.
RUN useradd --system --no-create-home ecomminux && install -d -o ecomminux /files /logs
COPY --from=build /app /usr/local/bin/app
USER ecomminux
# The operator address keeps its default, so it can be reached only from inside the container.
ENV ECOMMINUX_LISTEN=0.0.0.0:4000
EXPOSE 4000
# The image has no curl, so bash opens the connection.
HEALTHCHECK --interval=10s --timeout=5s --start-period=60s --start-interval=1s \
    CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/4001 && printf 'GET /ready HTTP/1.1\\r\\nHost: x\\r\\nConnection: close\\r\\n\\r\\n' >&3 && grep -q '^HTTP/1.1 200' <&3"]
ENTRYPOINT ["app"]
CMD ["run"]
