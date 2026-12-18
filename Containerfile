# The image of Goldfish Pond: one program, one subcommand per service.
# Built by .github/workflows/ci.yml and published as ghcr.io/wi-wissen/goldfish-pond.

FROM docker.io/library/rust:1.97-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked && strip target/release/goldfish-pond

FROM docker.io/library/debian:trixie-slim
LABEL org.opencontainers.image.source="https://github.com/wi-wissen/goldfish-pond" \
      org.opencontainers.image.title="Goldfish Pond" \
      org.opencontainers.image.description="The optional server for Goldfish OS devices"
COPY --from=build /src/target/release/goldfish-pond /usr/local/bin/pond
COPY examples/local/pond.json /usr/share/goldfish-pond/examples/local/pond.json
COPY examples/remote/pond.json /usr/share/goldfish-pond/examples/remote/pond.json
# Shared with the cache container: the zot configuration rendered from
# pond.json. A new named volume takes over this directory and its owner.
RUN mkdir -p /var/lib/goldfish-pond/zot && chown 65532:65532 /var/lib/goldfish-pond/zot
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/pond"]
CMD ["serve"]
