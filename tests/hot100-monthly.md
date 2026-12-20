# Monthly Hot 100

Benchmark list for `hot100_mixed_search_picks_the_chart_artist` in [`src/ytm/parse.rs`](../src/ytm/parse.rs). The test is ignored. `cargo test` does not run it.

Run it on the signed-in dev session (`dev/jb2.sqlite` and `dev/youtube.cookies`, the same files as `just run`). Stop `just run` first. The test opens that sqlite itself, and a running server holds the write lock. A live search waits one second (`delay`) so a chart run does not trip YouTube's rate limit. A row already in the results file does not wait, and is not searched again.

```
just hot100
just hot100 n=20
just hot100 n=20 official=1 user=0 seed=1 delay=1 fresh=1
```

`n=0` is this whole file. `n` above 0 runs [`scripts/hot100-sample.ps1`](../scripts/hot100-sample.ps1), which draws that many rows into `target/hot100-sample.jsonl`. The same `seed` and `n` repeat the same songs. A sample writes `target/hot100-sample-results.jsonl`. The full run writes `target/hot100-10y-results.jsonl`. `fresh=1` deletes that run's results file first. A finished run prints the pass and miss counts and exits 0. Misses stay in the results file.

`official` and `user` are `allowOfficialVideo` and `allowUserVideo`. Leave them empty to use the values in `dev/jb2.sqlite`. `0` or `1` overrides that run and does not write sqlite.

Each row was read from the Billboard Hot 100 page for that chart date, on 2026-12-17:

`https://www.billboard.com/charts/hot-100/YYYY-MM-DD/`

One chart a month, January 2017 through December 2026. The date is the last Saturday of the month. December 2026 is 2026-12-19, because the page for 2026-12-26 was not published. That is 120 charts, 100 songs each.

`headliner` is the credited artist, cut at the first featuring credit, slash, "with", comma, or "and". A two-word pair joined by `&` stays. A `(YYYY)` on the title is removed.

Duplicate headliner and title rows are removed. The earliest chart date is kept. The file is 3,870 songs. A search is `{headliner} {title}`.

Those results files are not this list, and they are not committed. The pass and miss counts from a finished full run go in the mixed-search note in [`HANDOFF.md`](../HANDOFF.md).
