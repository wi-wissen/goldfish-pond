# Goldfish Pond

This repository builds Goldfish Pond, the optional server for Goldfish OS devices
(https://github.com/wi-wissen/goldfish-os). Read `docs/CONCEPT.md` completely before
doing anything else; it separates what the maintainer decided from proposals and open
questions. `README.md` describes what is built and how to run it.

## Premises

- Every Goldfish OS device must keep working on its own when the server is away. The
  server adds services; it is never a requirement.
- Simple and industry standard, no tinkering: established tools and protocols (OpenID
  Connect, WebDAV, OCI registries, Docker Compose profiles); nothing self-invented where
  best practice exists.
- One configuration file, `pond.json`, says which services a server provides; each
  service can be switched on and off on its own. The same package runs locally (on a
  Goldfish OS device with the server role) and remotely (Docker Compose in the internet).
  A remote server does not offer the cache or wake service.
- Always multi-tenant (tenant = school), also with a single school.
- Verify every technique, image and version against current upstream documentation
  before building on it. If something does not work as the concept says, stop, report
  what you found and propose an alternative.

## How to work in this repository

- Work through the build plan in `docs/CONCEPT.md` (section 11) step by step. A step is
  finished when its "Done when" check passes; show the maintainer the evidence (CI run,
  test output). Keep the "State" column of that table current.
- Every service gets automated tests that run in CI and locally: unit tests in Rust and
  checks from outside in `tests/compose-test.sh`.
- Configuration problems name the file, the line and the reason in English and German,
  as `src/config.rs` does (same rules as the configuration files of Goldfish OS).
- Never commit secrets. Secrets come from the environment or `.env` (ignored by git);
  example files contain none.
- Repository text, code comments and commit messages are in English. The maintainer
  writes German; answer him in German, short and concrete.
- Commit in small steps with clear messages. No model names in repository content.
- The repository schulverwalter/beste.schule is confidential; do not quote its code
  anywhere.

## How to test

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
docker build -f Containerfile -t localhost/goldfish-pond:test .
tests/compose-test.sh          # needs docker compose, curl, jq, python3, ghcr.io
```

With Podman: start `podman system service --time=0 unix:///path/podman.sock` and set
`DOCKER_HOST=unix:///path/podman.sock`. Behind an HTTPS proxy with its own CA, set
`POND_TEST_CA` to the CA file (the cache then reaches ghcr.io through the proxy, see
`tests/compose.proxy.yaml`); for `docker build`/`podman build`, pass the proxy and mount
the CA at build time instead of changing the Containerfile.

Remove images, containers and volumes you created for tests when done.

## Things the maintainer decides, not you

- The licence and business model of this repository (no licence file until he decides).
- How sibling accounts of beste.schule are handled.
- Everything marked **Open** in `docs/CONCEPT.md`, and turning a **Proposal** into a
  decision.
- Changes in the goldfish-os repository that the server needs (server role, finding
  servers): propose them there, do not make them from here.
