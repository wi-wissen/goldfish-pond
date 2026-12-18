# Goldfish Pond

Goldfish Pond is the optional server for [Goldfish OS](https://github.com/wi-wissen/goldfish-os),
the Linux system for shared school computers. It adds services to the devices of a
school; it replaces nothing on them. **Every Goldfish OS device keeps working on its own
when the server is away.**

The same package runs in two places:

- **local**: on a Goldfish OS device with the server role inside the school network
  (the teacher PC for one room, or a central server for all rooms);
- **remote**: with Docker Compose on a host in the internet, run by a school, a school
  authority or the project.

One file, `pond.json`, says which services a server provides. Each service can be
switched on and off on its own. The concept, with what is decided and what is only
proposed, is [docs/CONCEPT.md](docs/CONCEPT.md).

> **Status: early development.** Nothing here is ready for schools yet. Built and tested:
> the configuration `pond.json`, the core service, the cache and the wake service. The
> Goldfish OS side (server role, finding servers, using the cache) is not built yet.

No licence chosen yet, all rights reserved until then.

## Services

| Service | What it does | Local | Remote | State |
|---|---|---|---|---|
| core | Answers `GET /.well-known/goldfish-pond` with version, tenants and switched-on services. Always on. | yes | yes | built |
| `cache` | Pull-through cache for the system image ([zot](https://zotregistry.dev)): fetches an image from its origin the first time a device asks and keeps it. | yes | no | built |
| `wake` | Wake-on-LAN: `POST /wake` sends magic packets to the devices of a room. | yes | no | built (not yet tried on real hardware) |
| `signin` | Sign-in with beste.schule or Kanidm (OpenID Connect). | yes | yes | designed, not built |
| `files` | Own files, class files, a shared folder; web interface and WebDAV. | yes | yes | not built |
| `config` | Delivers the configuration files of the devices; web interface. | possible | yes | not built |
| `classroom_certificates` | Time-limited classroom permissions for signed-in teachers. | yes | yes | not built |

A remote server refuses `cache` (the devices fetch updates straight from the origin, a
cache in the internet would only be a detour) and `wake` (the wake-up signal does not
leave the school network). Services not built yet are refused too.

## The configuration pond.json

```json
{
  "version": 1,
  "site": "local",
  "tenants": ["lopsgy"],
  "services": { "cache": true, "wake": true },
  "cache": { "images": ["ghcr.io/wi-wissen/goldfish-os"] },
  "wake": { "broadcast": "255.255.255.255", "port": 9 }
}
```

| Key | Meaning |
|---|---|
| `version` | always `1` |
| `site` | `"local"` (inside the school network) or `"remote"` (in the internet) |
| `tenants` | the schools on this server, at least one; 2 to 63 characters, lower-case letters, digits, hyphens |
| `services` | `true` or `false` per service: `cache`, `wake`, `signin`, `files`, `config`, `classroom_certificates`; a missing service is off |
| `cache.images` | images the cache may fetch, as `registry/path` without tag; default `["ghcr.io/wi-wissen/goldfish-os"]`. A school with its own fork of Goldfish OS lists its own image. |
| `wake.broadcast` | IPv4 broadcast address for the magic packets; default `255.255.255.255`, or the broadcast address of the devices' subnet, e.g. `10.1.255.255` |
| `wake.port` | UDP port of the magic packets; default `9` |
| `files.storage` | `"disk"` (default) or `"s3"`; for the files service, not built yet |

The rules are those of the Goldfish OS configuration files: unknown keys and keys that
appear twice are refused, UTF-8 with or without byte order mark, every problem names the
file, the line and the reason (in German when `LANG` starts with `de`):

```
$ docker compose run --rm core check
pond.json, line 5: a remote server does not cache: the devices fetch updates straight from the origin. Set "cache" to false or "site" to "local".
```

Examples without secrets: [examples/local/pond.json](examples/local/pond.json) and
[examples/remote/pond.json](examples/remote/pond.json). Secrets never go into
`pond.json`; they go into `.env` next to `compose.yaml` (ignored by git).

## Running it

Requirements: Docker with Compose v2.24 or newer, or Podman with its Docker-compatible
socket and Docker Compose. The image is `ghcr.io/wi-wissen/goldfish-pond`, for x86-64;
`:main` follows the main branch (there are no releases yet).

```sh
git clone https://github.com/wi-wissen/goldfish-pond.git
cd goldfish-pond
cp examples/local/pond.json pond.json     # or examples/remote/pond.json
# edit pond.json: tenants, services
echo "POND_WAKE_TOKEN=$(openssl rand -hex 32)" > .env   # only if wake is on
./pond-compose up -d
curl http://localhost:8080/.well-known/goldfish-pond
```

`./pond-compose` passes everything on to `docker compose`, after it has checked
`pond.json` and switched on exactly its services (as Compose profiles). Use it for every
command: `./pond-compose ps`, `./pond-compose logs`, `./pond-compose pull`,
`./pond-compose down`. After a change to `pond.json`, run `./pond-compose up -d` again:
services switched off are stopped and removed, the others restart with the new
configuration.

Settings in `.env` or the environment:

| Variable | Default | Meaning |
|---|---|---|
| `POND_IMAGE` | `ghcr.io/wi-wissen/goldfish-pond:main` | image of Goldfish Pond |
| `POND_CONFIG_FILE` | `./pond.json` | path of the configuration |
| `POND_DATA_DIR` | `./data` | data of the services (the cache's image layers in `cache/`) |
| `POND_HTTP_PORT` | `8080` | host port of the core service |
| `POND_WAKE_TOKEN` | none | secret for `POST /wake`, at least 32 characters; the wake service does not start without it |

Ports: core 8080 (configurable), cache 5000, wake 8081 (host network).

### Local, inside the school network

`"site": "local"`. The cache serves plain HTTP on port 5000 inside the school network;
devices check every image against the digest they learned from the origin, so the cache
needs no trust. How a Goldfish OS device runs the server itself (server role, Podman,
data under `/var/lib/goldfish-pond`) and how devices find it is the next part of the
work, in the goldfish-os repository.

Waking devices (until the sign-in service exists, the token in `.env` is the only
credential):

```sh
curl -X POST http://server:8081/wake \
  -H "Authorization: Bearer $POND_WAKE_TOKEN" -H "Content-Type: application/json" \
  -d '{"tenant": "lopsgy", "devices": ["aa:bb:cc:dd:ee:01", "aa:bb:cc:dd:ee:02"]}'
```

### Remote, in the internet

`"site": "remote"`. Put a TLS reverse proxy (for example Caddy or Traefik with Let's
Encrypt) in front of port 8080; the package itself does not terminate TLS yet. Before an
update, back up `pond.json`, `.env` and the data directory, then `./pond-compose pull` and
`./pond-compose up -d`.

## Development and tests

The program `pond` is written in Rust (toolchain pinned in `rust-toolchain.toml`); each
of our services is a subcommand (`pond check | profiles | serve | wake | render-zot`).

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
docker build -f Containerfile -t localhost/goldfish-pond:test .
tests/compose-test.sh
```

`tests/compose-test.sh` starts the package with `./pond-compose` as an operator would and
checks every service from outside, including a real pull through the cache from ghcr.io
and magic packets received on a UDP socket. It runs with Docker and with Podman (set
`DOCKER_HOST` to Podman's socket). Behind an HTTPS proxy with its own CA, set
`POND_TEST_CA` to the CA file.

GitHub Actions ([.github/workflows/ci.yml](.github/workflows/ci.yml)) runs all of it on
every push and pull request, and on `main` pushes the tested image to
`ghcr.io/wi-wissen/goldfish-pond:main` and `:sha-<commit>`.
