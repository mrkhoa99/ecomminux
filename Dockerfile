# The program to build: `ecomminux`, or `hello` for the sample project.
ARG BIN=ecomminux

# The parts of modules for Rust and for the admin, each without the other. A change of one does not build the other again.
FROM debian:trixie-slim AS parts
WORKDIR /parts
COPY modules rust
RUN mkdir admin && cd rust && for own in */admin; do mkdir -p "../admin/${own%/admin}" && mv "$own" "../admin/$own"; done

FROM rust:1.100-slim-trixie AS build
ARG BIN
WORKDIR /src
# Without the admin, so that a change there does not build the shop again.
COPY Cargo.toml Cargo.lock ./
COPY framework framework
COPY --from=parts /parts/rust modules
COPY shop shop
COPY examples examples
COPY tests tests
# The caches keep downloads and compiled code between builds. They are not part of the image, so the
# program is copied out.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin "$BIN" && cp "target/release/$BIN" /app

# The admin is made for exactly this shop: its description gives the client, and the types of the admin are checked against it.
FROM build AS description
RUN /app api > /api.json

FROM node:22-alpine AS admin-build
WORKDIR /src
COPY clients/typescript/package.json clients/typescript/package-lock.json clients/typescript/
COPY admin/package.json admin/package-lock.json admin/
RUN npm ci --prefix clients/typescript --ignore-scripts --no-fund && npm ci --prefix admin --ignore-scripts --no-fund
COPY clients/typescript clients/typescript
COPY --from=description /api.json clients/typescript/api.json
RUN npm run build --prefix clients/typescript
# The list of the modules in this shop.
COPY shop/Cargo.toml shop/
COPY --from=parts /parts/admin modules
COPY admin admin
RUN npm run build --prefix admin

# The website for staff: `docker build --target admin .`. SHOP is the address of the shop, as this container sees it.
FROM nginxinc/nginx-unprivileged:stable-alpine AS admin
ENV SHOP=http://app:4000 NGINX_ENTRYPOINT_LOCAL_RESOLVERS=1
COPY admin/nginx.conf.template /etc/nginx/templates/default.conf.template
COPY --from=admin-build /src/admin/dist /srv/admin
HEALTHCHECK --interval=10s --timeout=5s --start-period=20s --start-interval=1s \
    CMD ["wget", "-q", "-O", "/dev/null", "http://127.0.0.1:8080/"]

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
