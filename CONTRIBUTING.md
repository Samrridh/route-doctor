# Contributing to RouteDoctor

Run `npm ci`, `npm run check`, `node --test tests/*.test.mjs`, and `npm run build`. On Windows, also run `cargo fmt --check --manifest-path src-tauri/Cargo.toml` and `cargo test --locked --manifest-path src-tauri/Cargo.toml`.

Collector changes should cite the Windows API or client format used and include the version you tested. Normalize allowlisted values before they enter a report. Never add credentials, raw vendor logs, or a probe that runs without a user-selected target. Show unavailable and inferred evidence as such. Add a synthetic regression case when extending conflict interpretation.

Rust handles Windows collection, route decisions, targeted TCP tests, and saved snapshots. Tauri hosts the Svelte interface with WebView2. The browser build uses the same map and inspector with recorded observations and simulated incidents. Keeping the report model separate from desktop commands lets contributors test and improve the viewer from any platform.

To submit an incident, use the redacted export and inspect it before attaching it to an issue. Include the expected behavior, Windows build and client versions, and the last change you made. Avoid attaching raw packet captures or full vendor bundles.
