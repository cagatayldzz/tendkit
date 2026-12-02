# Architecture

TendKit is a Cargo workspace of small crates with a one-way dependency
direction; new crates and dependencies follow the layers below.

## Layers

```text
apps/tendkit-desktop ──► app ──► ui ──► model ──► client ──► protocol
                  │               ├────► updater ──► version
                  └───────────────┴────► storage

crates/engine ──► execute ──► plan ──► detect ──► process ──► protocol
                           └──► shellrc
```

| Crate | Owns | Depends on |
| --- | --- | --- |
| `app` | startup, windows, menus, key bindings, application actions | ui, model, storage, i18n, product, gpui-kit |
| `product` | product name, slug, and bundle identifier from `product.toml` | toml at build time |
| `protocol` | `InstallPlan`, `InstallStep`, `Recipe`, `Installation`, events, `EventDecoder`, `EngineRequest` | serde |
| `storage` | data directory, atomic writes, latest-version cache, window size | serde, product |
| `version` | numeric version comparison | none |
| `i18n` | `Language`, system language detection, `t`/`tf` over `locales/*.toml` | toml |
| `updater` | release lookup, download, verification, bundle swap | version, product |
| `client` | `EngineConnection` (spawn, cancel, acknowledge, watchdog), `EventValidator` | protocol |
| `model` | `AppModel`, `ToolRow`, tool update status, scan/plan/execute state, app update state | client, storage, updater, version, protocol, gpui-kit |
| `ui` | `Workspace` (Sidebar, StatusBar, Settings, Tag, Alert, Notification from GPUI Kit), assets, `platform` helpers, actions | model, storage, updater, protocol, product, gpui-kit |
| `process` | `Control` (cancel/continue), `command`, `curl`, `search_dirs`, `Sink` | protocol |
| `detect` | tool registry (`TOOLS`), detection, version parsing | process, protocol |
| `plan` | recipe selection, dependency order, release resolution, `manageable` | detect, process, protocol |
| `shellrc` | managed PATH block for `.zprofile`/`.zshrc` | none |
| `execute` | step execution, Homebrew package install, shell configuration, mutation lock | plan, detect, process, shellrc, protocol, product |

The desktop executable delegates to `tendkit_app::run`. The macOS bundle
script fills in its display name and identifier from the same product metadata
used by the runtime. The updater and release scripts use that name for assets.

## Process model

The engine stays a separate process. The application starts it with one
JSON Lines request on stdin and reads events from stdout (see
[protocol.md](protocol.md)). Process isolation keeps cancellation, the SIGTERM
watchdog, and the per-user mutation lock independent of the interface, and
lets the engine be tested without the GUI.

An engine operation runs on a background thread. Events cross a channel to a
GPUI foreground task that updates the `AppModel` entity and calls
`cx.notify()`.

## Conventions

- English for every identifier, comment, string, and document.
- The wire models live in one place (`protocol`); the engine and the client
  never define their own copies.
- `unsafe_code` is denied workspace-wide; the libc call sites are listed in
  [AGENTS.md](../AGENTS.md).

## Installation trust and version checks

Native Bun and Codex installs download the exact version's macOS release asset
from the official GitHub repository. Execution validates the release tag, asset
URL, and published SHA-256 digest before extracting only the expected binary.
Claude uses the exact version's official manifest and verifies the native
installer binary before running `install <version>`. Missing checksums fail
closed. HTTPS publisher metadata is the trust root; these checks do not provide
an independent signature against a compromised publisher account or server.
Homebrew packages additionally require the trusted leaf installer certificate
`Patrick Linnane (927JGANW46)`. Certificate rotation requires a reviewed update.
Archive binaries are staged beside their destination and replaced atomically.

The execution step runner and artifact runner are injectable for tests. Fakes
exercise cancellation, command failure, dependency blocking, checksum rejection,
and successful verification without installing real tools.

Version discovery is separate from management permission. Externally managed
installations can show release information while mutation remains blocked.
Homebrew installations retain their formula or cask version source; other
installations use the tool's default release source (not a manager-specific
channel). The model limits version lookup engines to three concurrent requests
and deduplicates queued tool IDs. Failed or expired lookups are unavailable for
update decisions; the detail view labels any retained version as cached and
shows its last successful check time. Successful entries expire after six hours;
failed requests retain the existing ten-minute retry cooldown.

Implicit Homebrew dependencies use `brew update --auto-update` with a one-hour
freshness interval. Explicit Homebrew selections force `brew update`. Formula
queries and installs disable automatic updates, so a plan refreshes metadata
once rather than refreshing it again for each package.

## Test layout

Rust test implementations live in each package's `tests/` directory, grouped
by subject. Tests needing private access are registered as external unit modules
using `#[cfg(test)]` and `#[path]`. Such packages disable automatic integration
test discovery and declare any integration targets explicitly. Packages with only
integration tests can use Cargo's default discovery. Production APIs stay private.
Keep new tests in this layout.

Developer builds (`debug_assertions`) disable application self-updates through
`model::APP_UPDATES_ENABLED`: startup checks, download and restart actions,
settings update pages, status badges, and notifications share that policy.
Tool version checks and tool updates remain available in every build.

## TendKit Doctor

Doctor is a read-only view of local scan evidence, with pure diagnostic rules in
`model::doctor` and GPUI Kit cards in `ui::doctor`. It reuses the engine scan and
adds no application-to-engine crate dependencies. Each `tool_detected` event
includes optional `path_entries`: the engine's inherited PATH, before discovery
adds known manager directories. The client checks that the context stays the
same throughout a response. Older engines without this field are shown as
having unknown PATH context, rather than as failing PATH checks.

The report distinguishes competing command names on PATH from installations
found only in known directories, version differences, and failed version probes.
PATH precedence uses the original directory order and never skips a broken first
binary to label a later one active. Canonical symlink duplicates remain collapsed
by detection. Missing optional tools are not health failures. No synthetic health
score or remote latest-version comparison is used. A report becomes complete
only after the engine response finishes successfully; partial or failed scans
cannot present passing results.

Doctor's Run Checks action starts a local scan without release lookups. The view
shows installation sources, versions, paths, explanations, and static diagnostic
commands that the user may copy into a terminal. It never runs repair commands,
installs tools, edits shell files, or deletes binaries. The scope text explains
that Finder's inherited PATH may differ from a terminal; aliases, functions,
relative PATH directories, and project-specific manager overrides are not resolved.

## Disk usage

`storage::disk` provides read-only filesystem inspection. `model::disk` runs it
on the background executor, stores results, and supplies cooperative cancellation.
`ui::disk` adds a sidebar destination with filesystem capacity, allocated sizes,
size bars, incremental listing, folder navigation, refresh, and stop controls. Scans begin in Home.

Each index build is bounded to ten minutes, one million visited entries, and 128 levels of nesting, never follows symbolic
links, and deduplicates Unix hard links. Errors and interrupted scans are marked
partial; directory totals are lower bounds. Filesystem capacity is obtained from
`df -k -P` independently of traversal. APFS shared blocks and snapshots mean
folder sizes cannot be reconciled exactly with filesystem usage. No deletion or
installation operations are exposed by this view.

The Environment destination (formerly Doctor) uses the same local diagnostic
rules. Disk inspection applies a conservative macOS privacy policy before any
metadata or directory access: personal privacy domains (including Library),
other users, mounted providers, and system data are excluded. Excluded rows show
no measured size and cannot be entered. The view distinguishes these exclusions
from read failures and interrupted scans. This intentionally trades coverage for
avoiding repeated permission prompts; it does not request Full Disk Access.
The disk view uses GPUI Kit Breadcrumb, Progress, Skeleton, Input, Button, and Tag
components with a compact capacity/navigation area that scrolls with the file list.
Search, name/size sorting, and hidden-item filtering work on the measured report.

Disk indexing starts once on first entry, or restores a versioned snapshot from
`disk-index.json` in the support directory. The index spans the disk root while
prioritizing the current user and retaining privacy exclusions. Every visited
directory stores its immediate entries and aggregate sizes. Folder navigation,
search, and sorting only query memory; they never traverse the filesystem.
Scan Again explicitly rebuilds the whole index. A stopped refresh preserves the
previous saved index when available. Initial partial results can be saved and
are marked incomplete; unmeasured locations display no size.
The cache is atomically written with mode 0600 and validated against its schema,
root, user home, timestamp, and size limit on load. The UI shows the snapshot
time since sizes and capacity are intentionally not live. Save failures keep
the in-memory index available and are disclosed.

## Native desktop release targets

Release preparation stamps the version once and shares identical Cargo inputs
with native macOS ARM64/x64, Windows x64, and Linux x64 build jobs. macOS and Linux
bundle both executables. Windows release builds compile the engine first and
embed its bytes in the client through `TENDKIT_ENGINE_PATH`. The portable ZIP
contains only `TendKit.exe`. Each engine operation extracts a fresh helper into
a unique temporary directory, hides its console window, and removes the helper
after the child exits. Engine code remains outside the application's dependency
graph. Windows debug builds continue to use the adjacent engine binary. All jobs must pass before centralized artifact validation,
checksum generation, and publication. macOS signing and notarization remain required
for both architectures; the updater selects its own architecture's archive.

`execute::unix` retains the macOS installation implementation. Windows execution
rejects mutations explicitly; Linux execution and plan preparation also reject
unsupported installation operations. Unix recipe unit tests remain independent
of host execution. Windows discovery uses executable suffixes and native search
paths, with a separate process supervisor. `shellrc` is Unix-only. Automatic
application updates are enabled only on release macOS builds. Preview limitations
are visible in the catalog and release notes; supported targets and runtime
requirements live in [platform-support.md](platform-support.md).

The release workflow uses a single ordered graph: validate → prepare → four
parallel platform jobs plus a parallel macOS lint/test job → verify → publish.
Platform jobs share the local `build-release` composite action; the macOS
lint/tests run once in their own job rather than inside each macOS build, which
would compile the GPUI tree again in every one. Verification assembles all five
packages, writes checksums, and uploads a single verified artifact for publication.
Publish rechecks the hashes after download. Push and pull request CI runs
script and formatting checks and core lint on Ubuntu, and tests the full
workspace on macOS.

## Icon generation

`crates/icon` is an independent development executable that renders
the desktop bundle’s `macos/icon.svg` with resvg to a 1024×1024 PNG.
`--dev` adds `badge.svg`; its lettering
uses paths so rendering does not require system fonts. It has no dependencies
on application or engine crates. Run `bun run icons` to build the renderer and
regenerate both committed macOS icons. The packaging script still uses macOS
`sips` and `iconutil` for resizing and ICNS packaging; Swift is not required.

## Disk exploration

Development directory summaries are derived from the saved disk index when
a folder is opened. Node dependencies (`node_modules`), Python environments
(`.venv`), and Rust output (`target` beside an indexed `Cargo.toml`) are
classified without additional filesystem access. Outermost recognized folders
contribute their allocated sizes once, preventing nested dependency trees from
being counted twice. Existing privacy exclusions and incomplete-scan semantics
apply. Row context menus reveal items, copy paths, and open macOS Terminal at
the folder (or a file's parent), passing paths directly as process arguments.

## Reviewed disk cleanup

The macOS and Linux disk toolbar opens a review dialog combining project candidates from
the disk index with a separate, bounded scan of default Bun, npm, pip, and uv
cache paths. macOS also includes Homebrew downloads and Xcode DerivedData,
which require manual selection. Linux uses `gio trash` and reports failures
without falling back to permanent deletion. Custom cache paths are not discovered. Failed or incomplete cache
measurements are omitted and reported; scans do not follow symlinks. Project candidates also come from indexed locations inside the current user's home.
A user can explicitly select a project in Desktop, Documents, or Downloads;
only its immediate verified outputs are offered, initially unselected. Protected
system, Library, hidden tool, and version-control locations stay excluded. `storage::cleanup` validates paths
and project markers on a background task, captures directory identity, and
revalidates immediately before each move. It excludes protected personal
folders, hidden tool roots (except the exact Bun package cache), VCS data,
symlinks and symlinked ancestors. Nested proposals are collapsed to avoid
overlapping moves. No new disk locations are scanned for cleanup.

Bun, npm, pip and uv caches, and Rust `target` directories with a sibling
`Cargo.toml` and a valid `CACHEDIR.TAG` are recommended and preselected.
`node_modules` beside `package.json` and `.venv` with `pyvenv.cfg` require
manual selection because removing them can disrupt project environments.
Displayed sizes are estimates from the saved scan; users should stop builds
and package installations before moving items.

The UI platform module calls Foundation's `NSFileManager` Trash API directly
through `objc2-foundation`. It never falls back to permanent deletion. The
move runs in the background, reports success or failure per item, and locks
selection while running. Persistent disk sizes are invalidated before the
first move; the in-memory index is discarded afterward, including on partial
failure. A new scan is required to display current sizes. Moving to Trash
does not itself free disk space. Validation tests inject a fake Trash backend
and never move real development tools or user files.

## Application management

The Applications destination owns a separate UI entity with its search, filters,
scan and removal status. `storage::applications` inventories app bundles in
`/Applications`, `~/Applications`, `/System/Applications` and
`/System/Library/CoreServices/Applications`, searching up to three levels of
subfolders without descending into bundle helpers. This inventory is separate
from the privacy-restricted disk index. It reads bounded `Info.plist` files
through macOS `plutil` and measures allocated bundle sizes without following
symlinks, with time and entry limits. Unknown sizes remain unknown.

System locations and protected filesystem flags prevent removal. Symlinked
or invalid bundles and the running copy of TendKit are also blocked. Removal
requires review of one bundle, revalidates the allowed application roots and
directory/metadata identity, and checks running GUI applications again through
AppKit before using the existing Foundation Trash API. It never elevates
privileges or bypasses macOS protection. Failures remain visible with Finder
available for inspection. Only the reviewed bundle is moved; user documents,
preferences, services and extensions are left to the application's own
uninstaller. Tests use temporary fixtures and an injected Trash backend, never
removing installed applications.

Application resource usage is sampled in the background every two seconds while
the Applications destination is active. Leaving the page cancels its sampling
task. The sampler reads PID, parent PID, process start time, cumulative CPU
time, RSS and executable path from macOS `ps`, without reading process arguments
or environment variables. Executables inside a bundle and matched descendants
are grouped by application; explicit bundle matches take precedence over
parentage. Bundle aliases are resolved for matching. CPU uses deltas between
successive samples (100% represents one core), with PID reuse detected through
start times. RAM sums RSS, so shared pages can be counted more than once.
First CPU samples and unavailable readings remain unknown. Tests use synthetic
process snapshots and do not inspect or alter real applications.

## Tool removal

The engine reports removal eligibility separately from update eligibility.
A removal plan targets the first detected installation of one tool and is
reviewed in the same confirmation dialog as installation plans. Execution
rebuilds the removal plan under the per-user mutation lock and checks the
selected installation against a fresh scan after the operation.

Homebrew packages use the owning Homebrew prefix and its normal dependency
checks. Verified npm global packages use their package manager.
Supported standalone commands are removed from their discovered location.
Default rustup installations use the rustup uninstaller with shell PATH
editing disabled. Homebrew itself, bundled npm, system tools, and installations
without a supported removal method remain under their original manager.
