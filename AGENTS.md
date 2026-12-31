# Agent notes

Work on `master`. JB2 plays YouTube audio in-process. Spec: [docs/md/internal-player.md](docs/md/internal-player.md).

Single-developer project. Do not create feature branches or pull requests unless explicitly asked.

## Todo

[HANDOFF.md](HANDOFF.md) is the todo. Meat Bag **todo** / “add to the todo” means write it there with enough context for the next Clanker (what, where, why, done-when). Do not add a separate TODO.md or a second list.

Read `HANDOFF.md` when Meat Bag asks to work on a todo, a handoff item, an item from that file, the open list, or the next item, and when a skill that uses that file is running. A general prompt leaves `HANDOFF.md` unread. Close each unit in that file: off **Open** when that list exists, top index matches when that file has an index, **Landed**, and a live-check line when the item named one. Mark **Live-checked** only after Meat Bag says the check passed. When Meat Bag asks for the open list, and again before the next item, pause on any unconfirmed live check. Rule: [`.cursor/rules/handoff.mdc`](.cursor/rules/handoff.mdc).

## Build

`cargo build`, `cargo test`, and `just build` stay warning-clean. A compiler warning is a defect in the same slice. Fix it before the unit is done. Rule: [`.cursor/rules/clean-build.mdc`](.cursor/rules/clean-build.mdc).

## Shipping

When the user says **ship it** (or equivalent):

1. Commit any pending relevant changes on `master`.
2. Push `master` to `origin`.

Do not open a PR, create a side branch, or ask whether to use a PR for a normal ship.

## Out of scope

Like, dislike, shuffle, repeat, and fullscreen are not this app. `/cmd/ytmd/like`, `like-state`, `dislike`, `shuffle`, `repeat-mode`, `switch-repeat`, and `fullscreen` stay `command not used`. Do not add buttons, handlers, or a YouTube rating call for them.

## Queue

JB2 is the source of truth and owns queue order. The hub list is the only queue.

## Overlay layout

Overlay Stage owns overlay position, canvas size, look, and panel size (`overlayLayout`). OBS `/overlay/` **must** follow every Stage layout change live (`event: overlay`): position, canvas, theme (including glass themes), seek, opacities, size, pulse, glass, hide, viz boxes. Same session, no refresh. Persisted layout is the reconnect fallback, not the live path. Do not treat a local CSS default as the source of truth.
