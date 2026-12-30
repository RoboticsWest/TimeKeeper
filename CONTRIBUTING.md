# Contributing to TK

## Getting Started
**Prerequisites:**
- [Rust](https://rust-lang.org/tools/install/) with the `wasm32-unknown-unknown` target
- [Dioxus CLI](https://dioxuslabs.com/learn/0.7/getting_started/) (`dx`) 0.7
- [GitHub CLI](https://cli.github.com/) (`gh`), to fetch the brand assets once
- For the desktop client: `webkit2gtk4.1-devel libxdo-devel pcsc-lite-devel` (Fedora names)
- [Pre-Commit](https://pre-commit.com/) (optional but recommended)

**Setup:**
```bash
git clone https://github.com/RoboticsWest/TimeKeeper.git
cd TimeKeeper
pre-commit install
gh release download v1.0.0 -R RoboticsWest/rw-brand -p 'rw-brand-*.tar.gz' -O - | tar -xz -C client
mv client/rw-brand-v1.0.0 client/brand
```

## Running
```bash
TIMEKEEPER_ADMIN_PASSWORD=dev-password cargo run
```
Open http://localhost:8080 and sign in as `admin`. In debug builds the server builds the web client with `dx` and serves it. With no `DATABASE_URL` it runs an embedded Postgres under `.pgdata/` (port 5434); `rm -rf .pgdata` starts over.

| Env | Default | |
|---|---|---|
| `DATABASE_URL` | embedded Postgres | |
| `TIMEKEEPER_LISTEN` | `127.0.0.1:8080` | |
| `TIMEKEEPER_WEB_DIR` | debug: built with `dx`; release: none | The web client's files, served at `/` |
| `TIMEKEEPER_ADMIN_PASSWORD` | | Sets the `admin` login's password at every start |

For hot reload while working on the client, keep the server running and in another terminal run `dx serve --platform web -p client --port 3000` from the repo root. It passes `/api` to the server on 8080.

Desktop client: `dx serve --platform desktop -p client --no-default-features --features desktop`.

Run `dx` from the repo root with `-p client`: inside `client/`, dx 0.7.10 panics on the workspace's `default-members`.

## Testing
```bash
cargo test --workspace
```
Tests start their own temporary Postgres.

## Project Structure
| **Directory** | **Description** |
|---------------|-----------------|
| `/server` | Server: HTTP + WebSocket API, Discord bot, migrations |
| `/client` | Dioxus web and desktop client |
| `/shared` | Types shared by the server and the client |

## Deploying
Pushing to `main` builds the app (`flake.nix`) and deploys it to staging on atlas,
`timekeeper.staging.roboticswest.org` (VPN only). Production (`timekeeper.roboticswest.org`) is
updated from infra's Deploy action with `timekeeper` and `prod`.
