<div align="center">
  <img src="apps/tendkit-desktop/macos/icon.svg" width="96" alt="">
  <h1>TendKit</h1>
  <p><strong>A native desktop app for developer tools, your environment, and disk usage.</strong></p>
  <p>
    <img alt="macOS 15 or later" src="https://img.shields.io/badge/macOS-15%2B-000000?logo=apple&amp;logoColor=white">
    <img alt="Apple Silicon and Intel" src="https://img.shields.io/badge/Mac-Apple%20Silicon%20%7C%20Intel-555555">
    <img alt="Rust stable" src="https://img.shields.io/badge/Rust-stable-b7410e?logo=rust&amp;logoColor=white">
    <img alt="GPUI Kit" src="https://img.shields.io/badge/UI-GPUI%20Kit-1f6feb">
  </p>
  <p>
    <a href="https://github.com/cagatayldzz/tendkit/releases/latest"><strong>Download for macOS</strong></a>
    &nbsp;·&nbsp;
    <a href="apps/tendkit-web/guide/index.md">User guide</a>
    &nbsp;·&nbsp;
    <a href="#run-from-source">Run from source</a>
  </p>
</div>

<br>

<table>
  <tr>
    <td width="50%"><img src="apps/tendkit-web/static/images/tools-light.svg" alt="TendKit tool catalog in light mode"></td>
    <td width="50%"><img src="apps/tendkit-web/static/images/tools-dark.svg" alt="TendKit tool catalog in dark mode"></td>
  </tr>
  <tr>
    <td align="center"><sub>Light</sub></td>
    <td align="center"><sub>Dark</sub></td>
  </tr>
</table>

TendKit detects Homebrew, Node.js, npm, Bun, Python, Rust, Codex, and Claude Code.
On macOS, review a plan before installing, updating, or removing supported tools.
The previews illustrate the desktop interface with sample data.

## Manage your environment

<table>
  <tr>
    <td width="33%" valign="top">
      <h3>Tools</h3>
      See installed versions and available updates. Review the source and path before applying changes.<br><br>
      <a href="apps/tendkit-web/guide/tools.md">Tool management guide</a>
    </td>
    <td width="33%" valign="top">
      <h3>Environment</h3>
      See which commands are on your PATH and diagnose competing installations.<br><br>
      <a href="apps/tendkit-web/guide/environment.md">Environment guide</a>
    </td>
    <td width="33%" valign="top">
      <h3>Disk Usage</h3>
      Find large folders, inspect development files, and review cleanup candidates.<br><br>
      <a href="apps/tendkit-web/guide/disk.md">Disk usage guide</a>
    </td>
  </tr>
</table>

## Settings

Choose light, dark, or system appearance. Settings also cover the interface
language, terminal PATH, and tool information refresh.

<table>
  <tr>
    <td width="50%"><img src="apps/tendkit-web/static/images/settings-light.svg" alt="TendKit settings in light mode"></td>
    <td width="50%"><img src="apps/tendkit-web/static/images/settings-dark.svg" alt="TendKit settings in dark mode"></td>
  </tr>
  <tr>
    <td align="center"><sub>Light</sub></td>
    <td align="center"><sub>Dark</sub></td>
  </tr>
</table>

## Run from source

TendKit is built with Rust and [GPUI Kit](https://gpui-kit.com). On macOS 15 or
later, install stable Rust, Bun, and the macOS Command Line Tools.

```sh
bun run dev
bun run check
```

Windows and Linux are inspection previews. See [platform support](docs/platform-support.md)
for the complete download matrix and feature availability.

## Documentation

- [User guide](apps/tendkit-web/guide/index.md)
- [Development and website commands](docs/development.md)
- [Architecture](docs/architecture.md)
- [Engine protocol](docs/PROTOCOL.md)
- [Release process](docs/releasing.md)
- [Project rules](AGENTS.md)
