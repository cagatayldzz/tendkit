---
title: Manage tools
---

The **Tools** page shows Homebrew, Node.js, npm, Bun, Python, Rust, Codex, and
Claude Code. Open **Details** to see a tool's version, source, and detected paths.

## Check for updates

Choose **Check for Updates** to check available releases. Use the **Updates**
filter to review tools with a newer version. A tool installed by another manager
can show a newer release even when TendKit cannot apply it.

## Install, update, or remove a tool

On macOS, choose an available action in **Details**, or select tools in the
catalog and choose **Review Plan**. Review the version, source, and any
dependencies in the confirmation window before starting.

A removal plan targets the first detected installation of the selected tool.
The confirmation shows that installation's path and explains what's removed.
TendKit rescans afterward so other installations remain visible.

npm is managed with its bundled Node.js installation. Homebrew itself and system
tools stay under their original installers. When an action is unavailable, use
the installation's original manager.

## Configure terminal PATH

Enable **Configure terminal PATH** in Settings to include shell changes in
installation plans. TendKit backs up the affected zsh files and edits its own
managed block. Open a new terminal session to pick up approved changes.
