# Development

```sh
bun run dev       # build and launch the app
bun run build     # local release build → dist/TendKit.app
bun run update    # update Cargo.lock for all workspace dependencies within manifest constraints
bun run check     # script tests, formatting, clippy, and tests
bun run test      # script and Rust tests
bun run icons     # regenerate the app icons
```

`scripts/app.sh` handles local development, builds, checks, tests, and icons.
For a debug bundle without launching it, use `bash scripts/app.sh --build`.
Both debug app commands reuse Cargo artifacts in `target/dev-app`.
Workspace checks and tests use Cargo's regular target directory, so alternating
between them and the app build preserves the cached debug app artifacts.

The Cargo workspace separates user-facing applications (`apps/`) from libraries,
bundled helpers, and development tools (`crates/`):

| Package | Role |
| --- | --- |
| `apps/tendkit-desktop` | desktop executable and macOS resources |
| `crates/app` | GPUI startup, window, menus, and actions |
| `crates/product` | product identity from `product.toml` |
| `crates/engine` | installation engine executable |
| `crates/icon` | development tool for rendering the desktop icons |
| `crates/protocol` | engine wire models and event decoding |
| `crates/client` | engine process connection and event validation |
| `crates/storage` | per-user files: caches, window size, app settings |
| `crates/updater` | TendKit self-update from GitHub releases |
| `crates/version` | version comparison |
| `crates/i18n` | interface languages (English, Türkçe) and system language detection |
| `crates/model` | application state (`AppModel`) |
| `crates/ui` | views built with [GPUI Kit](https://gpui-kit.com) |
| `crates/process` | supervised commands, downloads, search paths |
| `crates/detect` | tool registry and installation detection |
| `crates/plan` | planning and release resolution |
| `crates/shellrc` | managed PATH block for zsh files |
| `crates/execute` | plan execution |

`cargo run -p tendkit-desktop` runs the interface directly once the engine is built. A
Rust toolchain under `.tools` is picked up automatically if present.

Tests never install or modify real tools. To query the engine directly:

```sh
printf '%s\n' '{"protocol_version":1,"request_id":"manual","command":"scan"}' \
  | target/debug/tendkit-engine
```

## Website

The landing page and user guide live in `apps/tendkit-web`. Use Bun to install
the workspace dependencies and Node.js to run Docusaurus.

```sh
bun install
bun run docs:dev
bun run docs:build
bun run docs:preview
```

The build writes static files to `apps/tendkit-web/dist`. Set `DOCS_ORIGIN` and
`DOCS_BASE` to build for a specific domain and subdirectory.
