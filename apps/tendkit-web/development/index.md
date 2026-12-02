---
title: Development
slug: /development/
---

TendKit has a Rust desktop app and engine with a Docusaurus site in
`apps/tendkit-web`. The desktop app starts the engine as a separate process and
communicates with it via JSON Lines.

## Run the desktop app

Install stable Rust, Bun, and the macOS Command Line Tools, then run from the
repository root:

```sh
bun run dev
bun run check
```

## Work on the website

Use Bun and Node.js 20 or newer. Install the workspace dependencies and start
the docs server:

```sh
bun install
bun run docs:dev
```

Run `bun run docs:build` to generate the static site in `apps/tendkit-web/dist`
and `bun run docs:preview` to serve that output. Set `DOCS_ORIGIN` and `DOCS_BASE`
when building for a specific domain or subdirectory.

## Repository references

- [Architecture](https://github.com/cagatayldzz/tendkit/blob/main/docs/architecture.md)
- [Engine protocol](https://github.com/cagatayldzz/tendkit/blob/main/docs/PROTOCOL.md)
- [Development and tests](https://github.com/cagatayldzz/tendkit/blob/main/docs/development.md)
- [Release process](https://github.com/cagatayldzz/tendkit/blob/main/docs/releasing.md)
