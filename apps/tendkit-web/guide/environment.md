---
title: Inspect your environment
---

Open **Environment** to see what the engine found in the PATH it inherited when
TendKit launched. This view is read-only.

## Read the tool checks

A tool can have more than one detected installation. The report highlights the
first candidate on the inherited PATH and flags competing versions, failed
version checks, and tools detected outside that PATH. TendKit also scans known
manager locations, so a detected executable may need PATH configuration before
your shell can find it.

The PATH table lists directories in order and shows which detected tools are
located in each directory. Compare this with the command shown in the tool check
when you want to confirm what your own terminal session resolves.

Use the local refresh on this page to update detection and PATH evidence without
checking remote release versions.
