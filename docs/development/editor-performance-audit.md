# Editor performance and regression audit

17 December 2026 · AHEAD working tree based on `413f6638`

## What to read first

AHEAD was rediscovering edits by comparing unchanged text, rebuilding per-line gutter data and copying workspace state to paint two labels. These costs grow with the document or workspace even when a user types one character. A second issue was ownership of delayed work. Hiding the completion menu left a path for a late server or local reply to open it again.

The GitHub commit searches returned **407 distinct candidates** after deduplication, 171 from Zed and 236 from RSCODE. Searches covered editor performance, large files, latency, completions, stale results, LSP and caching. These were ranked search results with up to 60 hits per query. The table links the selected patches studied in detail. It separates RSCODE's native Rust implementation from a historical TypeScript fix in the same repository.

### Source paths

- Zed [buffer parsing](https://github.com/zed-industries/zed/blob/729ff577c89b4a54253cd8cde5fa253e7a0c6c88/crates/language/src/buffer.rs#L1868), [gutter layout](https://github.com/zed-industries/zed/blob/729ff577c89b4a54253cd8cde5fa253e7a0c6c88/crates/editor/src/element.rs#L1911), [completion refiltering](https://github.com/zed-industries/zed/blob/729ff577c89b4a54253cd8cde5fa253e7a0c6c88/crates/editor/src/completions.rs#L357) and [server-specific trigger checks](https://github.com/zed-industries/zed/blob/729ff577c89b4a54253cd8cde5fa253e7a0c6c88/crates/project/src/lsp_store.rs#L8528).
- RSCODE [incremental token updates](https://github.com/rokartur/rscode/blob/7fa68e6aa0d9ca846d16f3e88572b03522425cd2/native/crates/app/src/syntax.rs#L499), [background tokenization](https://github.com/rokartur/rscode/blob/7fa68e6aa0d9ca846d16f3e88572b03522425cd2/native/crates/app/src/syntax.rs#L706), [suggestion cancellation](https://github.com/rokartur/rscode/blob/7fa68e6aa0d9ca846d16f3e88572b03522425cd2/native/crates/app/src/workbench/suggest_controller.rs#L166), [refiltering](https://github.com/rokartur/rscode/blob/7fa68e6aa0d9ca846d16f3e88572b03522425cd2/native/crates/app/src/workbench/suggest_controller.rs#L593) and [indent guides](https://github.com/rokartur/rscode/blob/7fa68e6aa0d9ca846d16f3e88572b03522425cd2/native/crates/app/src/editor.rs#L465).
- AHEAD [editor](../../ahead-app/src/code_panel.rs), [proxy snapshots and cancellation](../../ahead-app/src/proxy_client.rs), [shell](../../ahead-app/src/app.rs), [Explorer](../../ahead-app/src/explorer_panel.rs) and [chat](../../ahead-app/src/session_panel.rs).

## Changes and failure cases

| Upstream patch | What went wrong | AHEAD response |
| --- | --- | --- |
| RSCODE [retain line tokens](https://github.com/rokartur/rscode/commit/f11ba9ae2efff474ca5f07d67c04465256682ce0) and Zed [visible prediction](https://github.com/zed-industries/zed/commit/93bc6616c697bee1ecf178e41597f0b294b0826b) | A small change triggered work across unrelated lines. | Use gpui-kit's immutable `InputEditsEvent` for single replacements. Compare both rope identities, validate byte ranges and use the existing diff for batched edits, whole-buffer IME rewrites, queued changes and resyncs. Repeated characters now keep the actual insertion offset. |
| Zed [semantic highlighting](https://github.com/zed-industries/zed/commit/e72e9d6ce77f8044e3301e4af52e08e723ecc303) | Token translation and allocation competed with input on the foreground thread. | Prepare nonempty syntax and semantic decorations on the GPUI background executor. Recheck request, generation, path and rope identity before installation. Empty replies skip document string creation. |
| RSCODE [scroll stalls](https://github.com/rokartur/rscode/commit/b6c75dfdf64fa4afdcabdd2f0784fb3fa288bd00) and [Explorer cloning](https://github.com/rokartur/rscode/commit/c5d3940d721591ce18b9a5edbcce6a56e3cd630f) | Scrolling paid for rows and styles outside the viewport. | Share anchor data and intersect agent ranges with visible rows. Keep Git hunks as intervals and binary-search visible lines. Clamp deletion marks at the current last row. Build the debounced Git text snapshot off the foreground thread. |
| RSCODE [unused chrome snapshots](https://github.com/rokartur/rscode/commit/c5880bdc90e0f55add00a01f26f5f3f32d83667d) | Drawing a small piece of UI gathered an entire model. | The title bar reads the branch string. LSP status and on-type trigger checks inspect the server map directly. Cached completion filtering skips the server snapshot. |
| Zed [Emmet flicker](https://github.com/zed-industries/zed/commit/86834887da048b504373acc184135011aa3390b2) and [stale refreshes](https://github.com/zed-industries/zed/commit/1a391ced25745cbc82de8169eddb0e5b36a83935) | A server can treat ordinary letters as triggers. Discarding the menu on every trigger makes it blink. Older requests can also overtake a new query. | Refilter up to five visible matches while refreshing an incomplete list. Complete extending queries can reuse the batch. Preserve the selected item by identity and adjust UTF-16 edit ranges when accepting before a refresh. |
| RSCODE [cursor events](https://github.com/rokartur/rscode/commit/539f374d1d096c10c87d82c47c1000ca0dca4a7c) and [Escape reopening suggestions](https://github.com/rokartur/rscode/commit/93ac64b5f88c637ed4172384f72716055e4754aa) | Cursor changes bypassed the controller. A deferred wait could reopen dismissed suggestions. The second patch is TypeScript. | Check movement after queued edit events settle. Escape and blur cancel the outstanding proxy request and invalidate local previews, retries and late replies. Accepting a visible item cancels competing refreshes. |
| RSCODE [blank line stalls](https://github.com/rokartur/rscode/commit/92678a91bac8a369d076e8c29daddf3b04f9e3af) | Looking for indentation separately for each blank line repeated the same search. | Checked AHEAD's own line walks. The conflict scanner is single-pass. File open now checks contiguous input for an opening marker before walking rope lines. Preview replacement also clears old conflict state and cancels its pending scan. |

## Existing protections and remaining risks

| Upstream patch | What to verify in AHEAD |
| --- | --- |
| Zed [filterText](https://github.com/zed-industries/zed/commit/52894d3f48ce22fdf88f93cdbebbb04f764e7c86) and [formatting after autoindent](https://github.com/zed-industries/zed/commit/d27ad54dd6173760121f9b2ca8f435f82159e072) | Ranking already uses server filter text. On-type formatting waits for the change event and rechecks document state. Keep tests for Unicode, snippets, auto-imports and indentation. Per-server trigger capability negotiation is a separate question from forwarding the trigger. |
| Zed [bounded syntax queries](https://github.com/zed-industries/zed/commit/1c33dbcb667e6c019408b165740aef4008bbceb8) | Moving decoration work off the UI thread still leaves full-document processing for nonempty responses. Profile parser, RPC and decoration time separately on a large single-line file before changing the query range. Keep multiline scopes correct. |
| RSCODE [long session growth](https://github.com/rokartur/rscode/commit/d3122c5bef6f8c8f1e90ff3725a61056dc9ecdd1) | Exercise repeated tab opens, request cancellation and workspace changes. Watch for pending callbacks, retained snapshots, excess watchers and idle CPU. A short test run cannot establish steady-state memory use. |
| RSCODE [per-edit p95](https://github.com/rokartur/rscode/commit/53188dc70d127993175d07a3a17d3728bedc4f0e) | Record individual key-to-frame and scroll samples. A fast median can hide occasional input stalls. Keep transport timings separate from painted-frame timings. |

Explorer already loads directories asynchronously and reuses cached children. Large Markdown previews already use a GPUI list of pages. The initial file read, decoding, hashing and page splitting can still cost time. The chat activity view already uses session and turn IDs. Stress it with a long tool history alongside typing to check for cross-panel work.

## Second pass through both histories

A second search found 138 more distinct candidates, 66 from Zed and 72 from RSCODE. It focused on terminal output, unnecessary redraws, idle CPU, Unicode and filesystem notifications. The most useful matches were in [Problems](../../ahead-app/src/workspace_panels.rs), [terminal input and rendering](../../ahead-app/src/terminal_panel.rs), the [PTY backend](../../ahead-app/src/terminal.rs) and [window subscriptions](../../ahead-app/src/app.rs).

| Upstream change | AHEAD finding and change |
| --- | --- |
| RSCODE [Problems scrolling](https://github.com/rokartur/rscode/commit/1a82b327c26ce46cacb1a2ed9abfacde41ff2999) and [scoped redraws](https://github.com/rokartur/rscode/commit/27881b1077b58f7fd900e0a30f80b43597a5cd93) | AHEAD built a widget for every issue on every redraw and observed the original editor after tab switches. The panel now subscribes to workspace diagnostics directly, indexes files in path order when drawn and builds rows through GPUI's variable-height list. The toolbar count covers the same workspace. |
| RSCODE [scan once per version](https://github.com/rokartur/rscode/commit/c7a26c1e8df3e480ed8e520b91811cc552f802ca) | AHEAD cloned LSP records and rebuilt message strings before checking whether they had changed. The editor and Problems list now share immutable per-file arrays. Identical publications skip invalidation. Owned diagnostics are still available when a code action needs them. |
| Zed [selection text on demand](https://github.com/zed-industries/zed/commit/7c643f4538453dab53a963456a0eed06f12fc8c2) and RSCODE [avoid wrapped text copies](https://github.com/rokartur/rscode/commit/623691cca63ae2e882e60a167f9aed1bce05162c) | The terminal was formatting all selected scrollback before handling any key. It now reads the selection for potential copy shortcuts. Windows Ctrl+C still reaches the shell when nothing is selected. |
| Zed [tab shaping](https://github.com/zed-industries/zed/commit/89722948b89b5c35bbf963721d5148384b75c712) | Alacritty already accounts for the tab stop in its grid. A second expansion by the text shaper displaced later cells. The display now substitutes a single space for the tab cell and leaves underlying terminal text alone. |
| RSCODE [bounded PTY work](https://github.com/rokartur/rscode/commit/7a8f9c84b0ac5f9efcf28ebeb1646c3ad349b21a) | Every open terminal used to poll on a 16 ms timer even when idle. Output now wakes the panel directly. Each turn handles up to 256 events, followed by a 16 ms yield. A two-second health check covers PTY failures without an exit event. Grid snapshots group consecutive cells directly in display order. |
| Zed [retained LSP subscriptions](https://github.com/zed-industries/zed/commit/3f16f7b9082f8828e4d6ae207d2349b1ef932517) | A detached AHEAD listener held the proxy that owned its sender. The core request loop upgrades a weak handle per request. The window owns the metadata task, so dropping the window cancels that subscription. Long-session memory use still needs a soak test. |

The Problems click handler also used to set the active editor's line number regardless of which file the diagnostic belonged to. The row now sends the reported file and both UTF-16 endpoints through the existing workspace navigation route. Opening the panel itself leaves the caret in place.

The GPUI test `problems_virtualize_rows_and_open_the_reported_utf16_range` publishes 10,001 issues in two files. It checks which rows are measured, clicks the second file's first issue, inspects the navigation request, republishes an identical batch and clears files independently. This covers the request through the UI mailbox. The test does not launch a real language server.

### Other failure modes worth testing

- [Zed's Unicode completion panic](https://github.com/zed-industries/zed/commit/448db20eaa87ed3ccd66e40b18cd2b784cc912ac) came from mismatched character and byte lengths. Keep non-ASCII prefixes in completion, replacement and undo tests.
- [RSCODE's detached tokenization work](https://github.com/rokartur/rscode/commit/0719b55f9e70b8d3349093a9231cf51dcea485f8) suggests measuring background syntax requests while many tabs are hidden. Preserve unsaved editor state and refresh quickly when a tab becomes visible.
- [Zed's filesystem watcher work](https://github.com/zed-industries/zed/commit/a0e37126e9456da0f6855cbfb202fa4efead6fec) suggests testing directory refreshes during a build that changes thousands of files. Count actual refreshes and measure how quickly the last change appears.

## Measurements

The manual `editor_change_latency` test compares the two production delta constructors in the same unoptimized test executable. It inserts one byte at varying rows in UTF-8 text, warms up for ten edits, records 100 samples per size and checks every replay outside the timed interval. The immutable snapshots are already available when timing starts. The table uses the isolated run from the first audit pass.

| Rows | Scan median | Event median | Scan p95 | Event p95 |
| ---: | ---: | ---: | ---: | ---: |
| 500 | 19.96 µs | 2.17 µs | 28.42 µs | 2.83 µs |
| 50,000 | 727.46 µs | 11.46 µs | 1,071.67 µs | 14.67 µs |

An earlier run alongside other tests measured 1,065.21 µs versus 19.38 µs at p95 for 50,000 rows. The second audit pass measured 1,323.96 µs versus 35.54 µs. These figures cover delta construction only. They exclude GPUI event delivery, transport, server work and drawing. The million-line gutter test checks storage and endpoint behavior without a timing threshold. The GPUI repeated-text test distinguishes the event path from a prefix scan because the two paths would select different insertion offsets in `ééé`.

Run from the repository root with the normal development environment.

```sh
source scripts/ensure-code-mode-v8.sh
cargo test --locked -p ahead-app --lib
cargo test --locked -p ahead-app --lib editor_change_latency -- --ignored --nocapture
```

For manual acceptance, open the repository's TODO file in preview and source modes. Expand a large directory twice. Type through a partial completion list, move the caret and press Escape before the response. Repeat with a large untracked file and an active agent turn. Capture first paint, p95 key-to-frame, p99 scrolling, idle CPU and retained memory separately. See the [editor backlog](../../TODO.md#editor).

## Quick Open and Explorer

The third search added 46 Zed and 39 RSCODE candidates after deduplication. It covered file finding, search, Explorer, Markdown and scrolling. Four patches were especially relevant.

- Zed [moved fuzzy results instead of cloning each one](https://github.com/zed-industries/zed/commit/5f27a0a02ab0f66755a15871b55f2cd8069325e0) and [filtered candidates before scoring](https://github.com/zed-industries/zed/commit/722f3089ed9ee8d4c9e8273812e324eb675215b6). AHEAD's [picker](../../ahead-app/src/quick_open.rs) now borrows the sorted file index. Its [ranker](../../ahead-core/src/search.rs) reuses one path string and skips allocating results that cannot beat the retained list's last entry. The cutoff uses the same score, directory distance and path ordering as the final sort. Every path still goes through the Unicode matcher.
- RSCODE [looked up the focused row directly](https://github.com/rokartur/rscode/commit/ffe3a77310e7bc4ee4d65960331c87aca5ec516a) and [cached sorted directory entries](https://github.com/rokartur/rscode/commit/da7312dc75eac05ec58dd6d8ddfd89e209b6555f). AHEAD already cached directory listings. A similar full scan happened on the UI thread every time Quick Open displayed recent files. AHEAD now looks up the active and recent paths by binary search in the existing sorted snapshot. Missing and duplicate paths stay hidden.

### Release measurements

The [profile](../../ahead-core/examples/quick_open_profile.rs) uses a sorted in-memory workspace, 20 recent files and one active file. Each size includes mixed case, accented names and groups of 100 files. The picker returns at most 40 results. The baseline used the previous picker helper moved unchanged into the core crate and the original cloned path iterator. The candidate used the production shared index and borrowed iterator. Both builds ran on the same Apple Silicon machine. The core feature graph contained no GPUI test support.

Each cell shows milliseconds before → after. Each variant ran three times, with a warm-up and 31 timed calls per case each run. The table uses the median of the three medians and the median of the three 95th percentiles. The runs were sequential in pairs, alternating which build ran first. Timings exclude fixture construction, result verification, the 60 ms typing debounce, RPC, indexing, disk access and drawing.

| Work | 1,000 paths median | 10,000 paths median | 100,000 paths median | 100,000 paths p95 |
| --- | ---: | ---: | ---: | ---: |
| Recent files on UI thread | 0.043 → 0.013 | 0.364 → 0.016 | 3.897 → 0.019 | 4.600 → 0.023 |
| No matches (`xyz`) | 0.170 → 0.115 | 1.844 → 1.175 | 17.924 → 12.215 | 20.952 → 12.893 |
| 1% match (`SessP`) | 0.174 → 0.120 | 1.789 → 1.297 | 18.596 → 12.822 | 19.729 → 13.409 |
| All files match (`rs`) | 0.406 → 0.340 | 4.224 → 3.429 | 42.877 → 33.743 | 45.654 → 38.728 |

Comparing the two smoke runs with `PRINT_MATCHES=1` gave identical output for all 210 ranked records, including scores, paths, distance and highlight positions. The profile also asserts recent-file order. The core tests compare bounded results with a full sort on 800+ paths, including Unicode and a strong late match.

### Work avoided

- The in-process proxy used to copy every indexed path for each workspace file request. The [dispatcher test](../../ahead-proxy/src/dispatch.rs) checks pointer identity from the index through the response, sorted order and the serialized JSON list. Quick Open and workspace search share the original allocation. A remote transport still has to serialize the paths.
- [Explorer](../../ahead-app/src/explorer_panel.rs) wrote each path and its NUL separator separately to Git. For 10,000 paths of 17 bytes each, buffering reduced 20,000 writes to six calls to a counting writer. The test verifies all 180,000 bytes including the final partial batch. This counts writes at the Rust writer boundary. Actual pipe writes may split. A separate test runs Git with 10,000 ignored names containing spaces and Unicode while draining stdout concurrently.

A separate optimized harness alternated direct writes and buffered writes to real Git, including process startup and reading the full result. All 10,000 generated paths matched the ignore rule. Three runs of 31 samples per variant gave median times of 69.1 → 71.0 ms, 37.2 → 37.9 ms and 39.5 → 38.4 ms. The first run overlapped proxy tests. There was no consistent elapsed-time win. The measurable gain here is the reduction in writer calls. Folder click-to-paint remains unmeasured.

Run the profile and focused checks from the repository root.

```sh
cargo build --release --locked -p ahead-core --example quick_open_profile
timeout 90 target/release/examples/quick_open_profile --smoke
timeout 180 target/release/examples/quick_open_profile
cargo test --locked -p ahead-core --lib quick_open
cargo test --locked -p ahead-proxy --lib workspace_files
cargo test --locked -p ahead-app --lib git_ignore
```

## Markdown first layout and Explorer refreshes

A fourth search returned 192 additional candidates after deduplication, 121 from Zed and 71 from RSCODE. [Zed's preview invalidation fix](https://github.com/zed-industries/zed/commit/0e2ce490656687ac1dce16fd581898517cf0534f) covered agent edits that bypass ordinary edit events. [Zed's watcher rescan change](https://github.com/zed-industries/zed/commit/cd7f1a0fb18dd6f2474fbb84c6d6a19cce72ec76) retained repository state through rescans. RSCODE's [earlier TypeScript Explorer](https://github.com/rokartur/rscode/commit/41b0bf63bea9503c1fd2d98abbed7e673fa6f9a6) reused previously resolved children. AHEAD keeps its existing GPUI tree and checks immutable snapshots before replacing cached state.

### Markdown

For documents larger than 64 KiB, [CodePanel](../../ahead-app/src/code_panel.rs) now copies at most 16 KiB on the foreground thread for pagination. It shows only complete pages and discards the unfinished tail. When a long code fence or paragraph leaves no complete page, the preview displays a loading message. The background job paginates the full snapshot, including the prefix, to preserve fence and task state. The preview owns that job and checks rope identity before installing the result. It restores the visible page and its pixel offset.

The release microbenchmark used a standalone harness with the production pagination functions, Ropey 2.0.0-beta.1 and gpui_shared_string 0.3.0. For each existing rope it alternated the previous `markdown_pages(&source.to_string())` and `initial_markdown_pages(&source)`, checking that every initial page exactly matched the corresponding full page. Each run used one warm-up pair and 101 timed pairs. The values below are medians of three runs for each statistic.

| Input | Initial pages / total | Foreground median before → after | Foreground p95 before → after |
| --- | ---: | ---: | ---: |
| Local TODO.md, 1,248,875 bytes | 6 / 270 | 676.3 → 9.4 µs | 883.8 → 14.8 µs |
| Same text repeated four times | 6 / 1,080 | 3,452.7 → 13.1 µs | 3,910.1 → 18.5 µs |

These figures measure copying and splitting before first layout. They exclude file reading, decoding, hashing, editor setup, scheduling, background work, Markdown parsing, layout and paint. The full pass still runs, so total pagination work increases slightly. The change removes under one millisecond of median foreground time on the real document. It does not by itself explain a long pause.

The GPUI test for preview highlighting counted one semantic token request and one extension syntax request before the fix. It now observes zero in preview, one of each after switching to editing and zero when switching back before the debounce expires. File synchronization and diagnostics stay active. The tests also cover the first layout, scrolling during pagination, reaching the last page, cache reuse, stale results, Unicode, fences and wrapped tasks.

### Explorer

[Explorer](../../ahead-app/src/explorer_panel.rs) stores paths and labels as GPUI shared strings. For 10,000 long file names, a regression test verifies that all 20,000 path and label fields in the rebuilt tree point to the original storage. Previously each field cloned a Rust String. This counts string copies only. Tree items and expansion state still have their own cost.

Directory scans compare sorted names, full paths and kinds on the worker. An unchanged scan leaves the tree, selection and cached entries in place while Git badges and ignore rules still refresh. A GPUI test covers changes to expanded and collapsed content, an unchanged scan with a new generation, and a repeated notification. Native click-to-paint timing remains open.

```sh
cargo test --locked -p ahead-app --lib markdown
cargo test --locked -p ahead-app --lib explorer_panel::
```
