---
title: Explore disk usage
---

Use **Disk Usage** to scan a directory, inspect large folders, and see how much
space development files occupy. TendKit identifies common directory types such
as dependencies, build outputs, and Python virtual environments.

## Review cleanup candidates

Open **Clean Up** to review supported candidates. Check the paths and sizes,
select the items you want to remove, and confirm the move to Trash. Some
categories require manual selection, and a partial scan reports sizes as lower
bounds.

**Choose Projects Folder** searches the folder you pick, including nested
projects, for `node_modules`, Rust `target`, and `.venv` directories.

On macOS, **Check App Data** looks in `~/Library/Application Support` for large
application caches and for folders whose app is no longer installed and that
have not changed for 30 days. Matching is by name, so read each path before you
select it. Nothing is selected for you.
