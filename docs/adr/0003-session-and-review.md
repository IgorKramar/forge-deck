# ADR 0003 · Keep one foreground request and index the current patch

Implemented for the 0.4 development branch, 2026-12-12. Builds on [the transport decision](0001-terminal-and-authentication.md) and [the provider decision](0002-multiple-forges.md).

## Context

The foreground has one active destination. A worker runs the provider CLI, polls cancellation and enforces a deadline. An idle input wait used to add about 100 ms to short requests. Parallel requests would not wake this loop. Running several provider clients would also complicate ordered writes, demo state, search budgets and host switching.

## Decision

Keep one worker, one active generation and one cancellation token. Poll input at 16 ms while loading, throttle spinner redraws to 100 ms and block up to 250 ms when idle. Treat request-construction failure as cancellation. Accept a response only if its generation is active, once. Clear rows when changing page or filter. A canceled queued task never starts a CLI. The channel itself remains unbounded. Repeated refresh replaces the previous read and can restart a CLI.

Keep up to 32 back-stack snapshots and 12 recent project summaries in memory. The switcher shows the failed count on the last unfiltered first CI page visited for that project. Opening a shortcut reads the project again. No scheduled refresh, disk response cache or speculative fan-out. Reconnect clears these views. A page may be stale even within one session. CLI account changes are not observable in this model.

A patch index stores UTF-8 byte offsets, old/new numbers, file markers and neighboring deletion/insertion pairs. Search still operates on logical lines. The renderer draws the visible rows at the current width. No local Git checkout, external pager or syntax runtime is required. A missing patch stays missing. The review reader carries native position data and never converts a displayed line number into a write request.

## Alternatives and next decision

A bounded pool is worth revisiting for a live multi-project CI view. First identify the authenticated account, separate foreground and background budgets, deduplicate equivalent reads, and define cancellation and cache invalidation for each destination. A disk cache would require a privacy policy for private code, a byte budget, expiry and a reliable account key. Neither alternative is needed for local navigation. Revert this feature set by returning to the previous binary. No new preference schema is required.
