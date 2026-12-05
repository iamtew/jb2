# Agent notes

Work on `master`. New / empty stores default `internalPlayer` on (JB2 plays audio). Existing sqlite `false` is not migrated. Pear-desktop is an opt-in fallback when `applied` is false. Handoff: [HANDOFF.md](HANDOFF.md). Spec: [docs/md/internal-player.md](docs/md/internal-player.md).

Single-developer project. Do not create feature branches or pull requests unless explicitly asked.

## Shipping

When the user says **ship it** (or equivalent):

1. Commit any pending relevant changes on `master`.
2. Push `master` to `origin`.

Do not open a PR, create a side branch, or ask whether to use a PR for a normal ship.

## Queue

JB2 is the source of truth and owns queue order. When the pear fallback is on (`applied` false), YTMD is a slave: after every queue write, read the queue back and correct it until it matches JB2. Do not trust insert position, move, or delete just because the HTTP call succeeded. One queue edit at a time. When the internal speaker is on, the hub list is the only queue; do not write pear.

## Overlay layout

Overlay Stage owns overlay position, canvas size, look, and panel size (`overlayLayout`). OBS `/overlay/` **must** follow every Stage layout change live (`event: overlay`): position, canvas, theme (including glass themes), seek, opacities, size, pulse, glass, hide, viz boxes. Same session, no refresh. Persisted layout is the reconnect fallback, not the live path. Do not treat a local CSS default as the source of truth.
