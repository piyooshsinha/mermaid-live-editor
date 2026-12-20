# mermaid-server

Backend for the editor: diagram storage, comments, and real-time co-editing.
One binary, one SQLite file.

## Why these choices

- **Axum** — the diagram API and the co-editing WebSocket live in one process,
  and axum handles both without a second runtime.
- **SQLite** — this is sized for a single machine. One file is far easier to
  back up than a database container with a volume, and the working set is a
  few thousand small text rows.
- **yrs** (the Rust port of Yjs) — co-editing needs a CRDT so two people
  typing converge without the server arbitrating edit order. `yrs::sync` gives
  the standard y-sync protocol, so the browser uses the stock `y-websocket`
  client rather than anything bespoke.

Each room holds an _authoritative_ document, not just a relay, which is what
lets someone joining late receive the whole diagram instead of only the edits
made after they arrived.

## Running locally

```sh
cd server
cargo run
# serves the built frontend from ../docs on http://localhost:8080
```

| Variable       | Default                    | Purpose                                         |
| -------------- | -------------------------- | ----------------------------------------------- |
| `PORT`         | `8080`                     | Listen port                                     |
| `DATABASE_URL` | `sqlite://data/mermaid.db` | Created if missing                              |
| `WEB_ROOT`     | `../docs`                  | Built SvelteKit output to serve                 |
| `CORS_ORIGIN`  | unset                      | Only needed if the frontend is served elsewhere |
| `RUST_LOG`     | `info,tower_http=warn`     | Tracing filter                                  |

`mermaid-server --health` probes the running instance and exits non-zero if it
is not serving; the container healthcheck uses it so the runtime image needs
no HTTP client installed.

## API

```
GET    /api/health
GET    /api/diagrams                     list (favourites first, then recent)
POST   /api/diagrams                     { name, code, config }
GET    /api/diagrams/{id}
PATCH  /api/diagrams/{id}                any subset of { name, code, config, favorite }
DELETE /api/diagrams/{id}
POST   /api/diagrams/{id}/duplicate
GET    /api/diagrams/{id}/comments
POST   /api/diagrams/{id}/comments       { anchor?, author, body }
PATCH  /api/comments/{id}                { resolved }
DELETE /api/comments/{id}
WS     /collab/{id}                      y-sync protocol
```

A comment's `anchor` is a node id or edge key (`L_A_B_0`) so feedback can point
at a shape. It is opaque text, not a foreign key: the diagram is Mermaid
source, so a node can be renamed out from under a comment. That orphans the
anchor rather than failing the write.

Manual layout and style are deliberately **not** columns. Both live inside
`code` — layout as a `%%` comment, style as Mermaid config — so the diagram
text stays the single source of truth.

## Deploying on the NUC

```sh
DOMAIN=mermaid.example.com docker compose -f docker-compose.prod.yml up -d --build
```

Caddy terminates TLS and reverse-proxies to the server. Set `DOMAIN` to:

- a **public** hostname → Caddy gets a Let's Encrypt certificate automatically
  (needs ports 80 and 443 reachable and DNS pointing at the NUC);
- a **LAN-only** name → Caddy issues one from its own internal CA; trust its
  root certificate once per client.

Either way there is no certbot and no renewal cron.

All persistent state is the `mermaid-data` volume. Back that up and you have
backed up the deployment.
