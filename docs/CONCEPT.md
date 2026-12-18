# Goldfish Pond: concept

The concept of the server for [Goldfish OS](https://github.com/wi-wissen/goldfish-os),
carried over from the maintainer's German concept page of 17 December 2026.

How to read it: a statement without a mark was decided by the maintainer (with the date
where known). **Proposal** marks what was derived from those decisions but not decided
by him. **Open** marks a question he has not answered. **Built** says what this
repository already has. Changing a proposal into a decision, or answering an open
question, is the maintainer's call.

## 1. Purpose and principles

- A lean, current alternative to IServ, linuxmuster and UCS for Goldfish devices (16.12.).
- One server program with many services, each service switched on and off on its own.
  The same container runs locally on a Goldfish device and remotely in the internet
  (16.12., confirmed 17.12.).
- **Every device must work on its own. The server is an addition, never a requirement**
  (17.12.: "the top premise").
- Standard instead of tinkering: established techniques, small building blocks, Rust
  welcome; nothing self-invented where best practice exists (16.12., 17.12.).
- Always multi-tenant, also with a single school. A school authority (Träger) can run one
  server for many schools (16.12., 17.12.).

## 2. Building blocks

The devices fetch the same JSON files that come from the installer stick today (16.12.).
The server adds services; it replaces nothing on the device.

### 2.1 Services

| Service | What it does | Local | Remote | Depends on | Data it holds |
|---|---|---|---|---|---|
| `cache` | Cache for the system image; says "loading", then devices wait (17.12.). Flatpak apps: **open**. | yes | no (17.12.: "would be nonsense") | nothing; zot as the tool **Proposal** | image layers, no personal data |
| `wake` | Wake-on-LAN for the devices of a room, e.g. before an update is handed out (16.12.) | yes | no, needs the school network **Proposal** | device list with MAC addresses; the order may come from the control service (16.12.) | device name, MAC address |
| `config` (control service) | Delivers the JSON files per school, room and device; web interface to edit them; devices report image version, last seen, hardware (16.12.). Built by us, small (17.12.). | possible **Proposal** | yes, its typical place (16.12.) | sign-in (for the web interface) | configuration, device list, reports; Wi-Fi password per device encrypted **Proposal** |
| `signin` | beste.schule and Kanidm, both built in from the start (17.12.). Delivers user, role, classes. | yes | yes | beste.schule (external, OAuth/OpenID Connect) or Kanidm (own container) **Proposal** | with beste.schule: only id, name, role, groups; with Kanidm: the accounts themselves |
| `files` | Own files, files of the class, one shared folder. Upload (drop zone), download, rename, move, copy. Web interface plus WebDAV (17.12.). | yes (server disk) | yes (S3 storage, 17.12.) | sign-in | files of pupils and teachers |
| `classroom_certificates` | After sign-in, teachers get a time-limited permission restricted to rooms; the devices trust only the issuing authority (17.12.) | yes **Proposal** | yes **Proposal** | sign-in (role teacher), school key | the school's private key |

"Local" = container on a Goldfish device in the school (the teacher PC for one room, a
central server for all rooms). "Remote" = Docker Compose at a school, a school authority
or the maintainer.

### 2.2 One container or several

Decided: "one server program, many services" (16.12.) and "the same container as on the
teacher PC" (17.12.).

**Proposal:** one image `ghcr.io/wi-wissen/goldfish-pond` with our services (core,
control, files, sign-in bridge, wake); Kanidm and zot run as their own containers beside
it, only when their service is on. The same composition on the device. **Open:** whether
this still counts as "one container" for the maintainer.

**Built:** one image with one program `pond`; each of our services is a subcommand and
runs as its own Compose service from that image. zot runs from its upstream image.

## 3. Operation: local and remote

### 3.1 Local server on a Goldfish device

A Goldfish device with the role "server" loads the container. The teacher PC is the local
server for one room, a central server serves all rooms (17.12.).

For every device with the server role, including the teacher PC (17.12.):

- Data stays. The container's area is never emptied at boot; only the home of the shared
  account is reset.
- Stays on. No suspend while it offers services. Updates never restart on their own anyway.
- A larger disk for cache and files.

Difference: the teacher PC is switched off after lessons, the central server is not. If
the local server is off, devices go to the next one in the chain (17.12.).

Today `device.json` knows `"role": "teacher"` or `"pupil"`, plus the switch "teacher PC"
in Device setup; a role in the stick's `device.json` wins (17.12.). There is no role
`"server"` yet.

- **Proposal:** `"role": "server"` as a third value. `"teacher"` also switches on the
  local server for its own room, `"server"` for all rooms, without the classroom app.
- **Proposal:** data under `/var/lib/goldfish-pond/`; bootc keeps `/var` across updates.
- **Proposal:** Podman with systemd (Quadlet) on the device, started at every boot. The
  maintainer said "Docker"; it is the same container image. Whether Podman is in the
  Goldfish OS image is unchecked.
- **Proposal:** the server version is tied to the Goldfish OS image version; a device
  update brings the matching server version.

### 3.2 Remote server

- Docker Compose (17.12.). Run by the maintainer for his school, by a school authority for
  many schools, or by a single school (16.12., 17.12.).
- Image public on the GitHub Container Registry (17.12.).
- Offers no cache (17.12., 23:03). Wake does not work from there **Proposal**.
- **Proposal:** fixed version in the Compose file, changed with `docker compose pull`;
  back up database and files first.

### 3.3 One configuration format for both

Decided: the server is told which services it provides (17.12., 23:03). The format was not
decided.

**Proposal, built:** one JSON file `pond.json` with the rules of the stick files
(`"version": 1`, unknown keys refused). On a device it comes from the stick or Device
setup; on a remote server it lies next to the Compose file. A service a server cannot
provide (cache in the internet) is refused with a clear message. See README.md for the
schema.

### 3.4 How devices find and ask servers

- Decided: the device asks the local server first. If it does not offer a service, the
  device asks the remote one, finally the origin (16.12., 17.12.). The local server can
  differ per room (17.12.).
- Decided for the classroom: devices find each other over mDNS, without fixed IP addresses
  (17.12.); all devices of a school count as in the same network (16.12.).
- **Proposal:** servers announce themselves over mDNS (`_goldfish-pond._tcp`, TXT: school,
  room, services). The device takes the server of its room first, then one for all rooms.
- **Proposal:** a new stick file `server.json` with address and tenant, e.g.
  `{"version": 1, "url": "https://pond.example.de", "tenant": "lopsgy"}`. Without the file:
  no remote server, everything as today.
- **Proposal, built:** every server answers `/.well-known/goldfish-pond` with version,
  tenants and switched-on services. The device decides per service whom it asks.
- What the control service sends overrides the values from the stick (16.12.).

## 4. Sign-in and identity

- beste.schule and Kanidm are both built in from the start (17.12.). beste.schule speaks
  OAuth/OpenID Connect (16.12.). No user management of our own (16.12.); Kanidm covers
  schools without beste.schule.
- On the device, the guest session with our sign-in window "My files" stays. No mandatory
  sign-in; "continue without signing in" always stays (16.12.). With a server, the window
  opens the sign-in page of the server or of beste.schule (16.12.).
- Whoever signs in as a teacher gets the classroom management (16.12.). At the teacher PC,
  whoever sits in front of it is a teacher; that is accepted (17.12.).
- With beste.schule, classes come from the master data, not from the timetable (17.12.).
  What exactly is delivered after sign-in is in its API documentation, still to be read.
- **Proposal** (not confirmed explicitly): at sign-out, disconnect the drive, delete the
  access, revoke the sign-in; no web session is left on a guest PC.
- **Proposal:** Kanidm is not in Fedora 45, so it runs as a container. Whether Kanidm
  delivers groups for classes was unchecked; see 4.1.

### 4.1 Interface of the sign-in service (design, not built)

Nothing of this is built; it needs a beste.schule test tenant, which this repository does
not have.

- Per tenant, pond.json names one identity provider:
  `"signin": {"tenants": {"lopsgy": {"provider": "beste.schule" | "kanidm", "issuer": "https://..."}}}`.
  The client secret never goes into pond.json; it comes from the environment or a secrets
  file (`POND_SIGNIN_<TENANT>_SECRET`).
- The server is an OpenID Connect relying party: authorization code flow with PKCE (S256),
  discovery through `<issuer>/.well-known/openid-configuration`. This is what both sides
  offer; nothing is invented.
- Claims the server needs: `sub` (stable id), `name`, a role (pupil, teacher), the groups
  (classes). It keeps only these.
- The device's sign-in window opens `https://<server>/signin?tenant=<id>` in a browser
  window; after sign-in the server hands the device a short-lived token for the files
  service (WebDAV, see 5) and, for teachers, the classroom certificate (9). Sign-out
  revokes both.
- Verified upstream (Kanidm stable documentation, December 2026): Kanidm supports OIDC
  discovery per client (`https://<idm>/oauth2/openid/<client_id>/.well-known/openid-configuration`),
  requires PKCE S256, supports public clients, and delivers group membership with the
  scopes `groups`, `groups_name` or `groups_spn`. Classes as Kanidm groups therefore work
  without extensions.

What needs the maintainer: the issuer URL and whether beste.schule offers OIDC discovery;
which claims carry role and classes (a plain list of groups is easiest), whether one client
registration per school is needed, a test school with test accounts, and how sibling
accounts are handled (see 10).

## 5. Files

- Assumption: most schools already have storage (Windows server, LernSax, Nextcloud).
  "My files" mounts it today through `netdrives.json`. The server builds nothing for that
  (17.12.).
- For everyone without storage: our own, very small files service, probably in Rust. Web
  interface with drop zone, download, rename, move, copy. Nothing more. Plus WebDAV (17.12.).
  No OpenCloud, no Nextcloud (17.12.).
- Folders: own files, files of the class, one shared folder. Uploads belong to the account
  (17.12.).
- Access from outside in the browser and on the device as a drive in "My files" (17.12.).
- Storage: S3 (17.12.). Locally, the maintainer thought of "a computer with 1 TB in the
  school" (16.12.). Working assumption told to the maintainer and not contradicted:
  storage selectable, local disk as the default, S3 optional. `pond.json` already accepts
  `"files": {"storage": "disk" | "s3"}`.
- Gap: mounting over WebDAV needs a name and password, a web sign-in gives none.
  **Proposal:** because the files service is ours, it issues a short-lived access token
  after the web sign-in, deleted at sign-out.
- The classroom lock "disconnect drives" also applies to these drives (17.12.).

## 6. Cache chain

- Decided order (17.12.): local server (the teacher PC per room, else the central one) →
  remote server → origin (ghcr.io). If the local one says "loading", the device waits a
  limited time and otherwise downloads itself (16.12., 17.12.).
- New (17.12., 23:03): the remote server does no caching. For the cache, the chain is in
  practice: local server → origin. The chain applies per service. Working assumption told
  to the maintainer: the local server fetches straight from the origin.
- Distribution: plain download from the local server, no multicast (16.12.).
- P2P between pupil devices: raised as a question (16.12.), not pursued in favour of the
  teacher PC.
- Before distributing, the teacher PC can wake the devices of the room (16.12.).
- **Proposal:** the device first asks the internet for the exact digest of the current
  image and then loads exactly that content. A wrong cache cannot slip anything in; no
  image signature is needed.
- Flatpak apps: **open**. Possible: an app copy on the local server as an extra source.
- Later, not for the start: a teacher hands out an app to the room spontaneously, only
  until the next restart (16.12.).

**Built:** the `cache` service runs [zot](https://zotregistry.dev) v2.1.24 as an on-demand
pull-through cache. Only the images listed in `pond.json` are fetched (default
`ghcr.io/wi-wissen/goldfish-os`); anonymous clients can read, not push; the digest of the
origin is kept, also for Docker-format images. Verified upstream and relevant for the
device side (step 4): zot's sync option `onDemandInBackground` answers a missing image
immediately with 404 and fetches it in the background; that is a standard way to give the
"loading, ask the origin meanwhile" behaviour without our own protocol. On the device,
bootc reads registry mirrors from `containers-registries.conf`; the local cache speaks
plain HTTP inside the school network, so the mirror entry needs `insecure = true`, which
is acceptable only because the device pulls by digest.

## 7. Tenants

- Always multi-tenant; with one school it is just one tenant (16.12., 17.12.).
- A school authority runs one server for many schools and sees its schools (16.12.).
- **Proposal:** tenant = school. Each school has its configuration, devices, sign-in
  (own beste.schule entry or own Kanidm realm), file area, classroom key. A school never
  sees data of another.
- **Proposal:** the school authority as a level above, seeing devices and configuration of
  its schools, not files.
- Known obstacle: OpenCloud did not handle several schools in one instance (16.12.). With
  our own files service this goes away.

**Built:** `pond.json` requires a list of tenants from the start; the wake service accepts
only orders for a configured tenant.

## 8. Security and data protection

### 8.1 What lies where

| Data | Personal | Local | Remote |
|---|---|---|---|
| Image and app cache | no | yes | no |
| Configuration, device list, reports | barely: device names like r204-07 | possible | yes |
| Wi-Fi password | no, but secret | today only on stick and device. With the control service: encrypted per device **Proposal** | |
| Accounts (id, name, role, classes) | yes | with beste.schule the source is there, the server keeps only what it needs **Proposal**; with Kanidm in the server | |
| Files of pupils and teachers | yes | disk | S3 |
| Private key of the classroom | no, but secret | today in `classroom.json`, readable by root only. With a server: at the server, teachers get time-limited certificates (17.12.) | |

### 8.2 Rules

- Security by best practice, nothing self-invented (17.12.).
- **Proposal:** the control service cannot run commands on devices. The configuration is
  signed with a key that is not on the server; whoever takes over the server does not
  control all devices.
- **Proposal:** only encrypted connections (TLS) for sign-in, files and configuration. The
  cache needs no trust, because the digest is checked.
- **Proposal** (GDPR): the school is the controller. If a school authority or the
  maintainer runs the server, that is processing on behalf with a contract under Art. 28
  GDPR. Hosting in the EU. As little data as possible, short log retention, deleting an
  account deletes its files after a period. Someone with data-protection expertise must
  check this; nothing is checked.

**Built:** until the sign-in service exists, the wake service accepts orders only with a
shared secret token from the environment (`POND_WAKE_TOKEN`, at least 32 characters),
compared in constant time.

## 9. Decided

- Own repository wi-wissen/goldfish-pond, public, created 17.12.; name "Goldfish Pond".
- One server, many services, each switchable; the same container locally and remotely.
- The device asks local first, then remote, then the origin; the local server can differ
  per room.
- The remote server does no caching.
- Always multi-tenant; one school authority for many schools.
- Remote with Docker Compose; delivery through the GitHub Container Registry.
- beste.schule and Kanidm both from the start.
- Own small files service with web interface and WebDAV, storage S3, instead of OpenCloud.
- The guest session with the sign-in window stays, no mandatory sign-in.
- No multicast.
- Central server = Goldfish OS with role "server"; the teacher PC is the small case of it.
  Persistence and staying on apply to every device with the server role.
- Build the control service ourselves, compact; not Flight Control.
- All devices of a school in the same network.
- With a server: time-limited, room-restricted permissions instead of a permanent key;
  teachers in the room control it, if nobody is there a teacher from another room may look
  in.
- Goldfish OS under GPL-3.0-or-later.

## 10. Open

- **Licence and business model of this repository.** No licence chosen yet; all rights
  reserved until then. Without a licence nobody may use the code, not even a school that
  wants to run it itself.
- **Sibling accounts** with beste.schule (concerns only our files service): mount all
  children, or forbid it. Not decided.
- The cache chain "local → remote → origin" (morning of 17.12.) against "remote does no
  caching" (17.12., 23:03): the later statement applies, the chain is read per service.
  To be confirmed.
- Files local or S3: working assumption "selectable, disk default, S3 optional", not
  decided as such.
- Roles in `device.json`: does "teacher PC" switch on the local server automatically, or
  is "server" its own switch? Can a device be teacher PC and central server at once?
- One container or Compose with several (see 2.2).
- Docker or Podman on the device.
- Where does the control service run if a school has only a local server? How does it
  override the values of Device setup (teacher PC switch, room)?
- Reachability from outside: how a server in the school gets into the internet safely
  (files from home) is not examined.
- Flatpak cache and waiting time at "loading".
- What beste.schule delivers after sign-in and which changes are needed there.
- Classroom key: how the move to server certificates works without changing the devices.
- Signature of the configuration and encrypted Wi-Fi passwords per device: only proposals.
- Data-protection documents for operation by a school authority or the maintainer.

## 11. Build in small steps (Proposal)

The order is a proposal, not decided. Tenants are in the data model from step 1.

| # | Step | Done when | State |
|---|---|---|---|
| 1 | Skeleton: README, image build to ghcr.io, Compose file, `pond.json` with service switches and tenants, `/.well-known/goldfish-pond`. | `docker compose up` starts; the address names exactly the switched-on services; an impossible service is refused. | **Built**, tested in CI |
| 2 | Server role in Goldfish OS: role in `device.json` and Device setup, container via Podman at boot, data under `/var`, no suspend. | VM test: server device starts the container, data survives restart and update, pupil device unchanged. | in goldfish-os, not started |
| 3 | Finding: mDNS announcement, `server.json` on the stick, chain per service on the device. | VM test with two devices: device finds the room server, falls back when it is off, without server everything as today. | not started |
| 4 | Cache for the system image with digest check and "loading". | VM test: second device loads from the teacher PC; a manipulated cache is refused; without cache it loads from ghcr.io. | server side **built** (zot pull-through, digest kept); device side not started |
| 5 | Wake before distributing. | On real hardware (a VM cannot do Wake-on-LAN). | server side **built** (HTTP order → magic packets); real hardware not tested |
| 6 | Sign-in: beste.schule and Kanidm, sign-in window opens the web sign-in, role known. | VM test with Kanidm; test against beste.schule with a test school. | interface designed (4.1) |
| 7 | Files: web interface, WebDAV, token for "My files", disk or S3, class and shared folder. | Upload in the browser, file appears on the device; sign-out disconnects; classroom lock disconnects. | not started |
| 8 | Control service: JSON files per tenant, room, device; web interface; device reports. | A change in the web interface reaches the device like "Read from stick"; overview shows version and hardware. | not started |
| 9 | Time-limited classroom permissions from the server. | A signed-in teacher controls the room without a key on the device; not after expiry. | not started |
| 10 | Operation for school authorities: several tenants, backup, update guide. | Two schools on one server see nothing of each other. | not started |
