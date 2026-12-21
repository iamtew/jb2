# Monthly Hot 100

Benchmark list for `hot100_mixed_search_picks_the_chart_artist` in [`src/ytm/parse.rs`](../src/ytm/parse.rs). The test is ignored. `cargo test` does not run it.

Run it on the signed-in dev session (`dev/jb2.sqlite` and `dev/youtube.cookies`, the same files as `just run`). Stop `just run` first. The test opens that sqlite itself, and a running server holds the write lock. A live search waits one second (`delay`) so a chart run does not trip YouTube's rate limit. A row already in the results file does not wait, and is not searched again.

```
just hot100
just hot100 n=20
just hot100 n=20 official=1 user=0 seed=1 delay=1 fresh=1
```

Arguments are `name=value`. Leave one out to keep its default. `just --list` shows the names.

| Argument | Default | Meaning |
| --- | --- | --- |
| `n` | `0` | `0` searches this whole file (3,870 songs). `n` above 0 draws that many rows with [`scripts/hot100-sample.ps1`](../scripts/hot100-sample.ps1) into `target/hot100-sample.jsonl`. |
| `official` | sqlite | `allowOfficialVideo`. Empty keeps `dev/jb2.sqlite`. `0` or `1` overrides this run and does not write sqlite. |
| `user` | sqlite | `allowUserVideo`. Same rule as `official`. |
| `seed` | `1` | Sample draw. The same `seed` and `n` repeat the same songs. Unused when `n=0`. |
| `delay` | `1` | Seconds to wait after each live search. A row already in the results file does not wait. |
| `fresh` | `0` | `1` deletes that run's results file first. `0` resumes: a row already there is not searched again. |

A sample writes `target/hot100-sample-results.jsonl`. The full run writes `target/hot100-10y-results.jsonl`. A finished run prints the pass and miss counts and exits 0. Misses stay in the results file.

Each row was read from the Billboard Hot 100 page for that chart date, on 2026-12-17:

`https://www.billboard.com/charts/hot-100/YYYY-MM-DD/`

One chart a month, January 2017 through December 2026. The date is the last Saturday of the month. December 2026 is 2026-12-19, because the page for 2026-12-26 was not published. That is 120 charts, 100 songs each.

`headliner` is the credited artist, cut at the first featuring credit, slash, "with", comma, or "and". A two-word pair joined by `&` stays. A `(YYYY)` on the title is removed.

Duplicate headliner and title rows are removed. The earliest chart date is kept. The file is 3,870 songs. A search is `{headliner} {title}`.

Those results files are not this list, and they are not committed. The pass and miss counts from a finished full run go in the mixed-search note in [`HANDOFF.md`](../HANDOFF.md).
