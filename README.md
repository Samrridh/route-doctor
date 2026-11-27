# RouteDoctor

A Windows network explorer that shows which VPN services are running, what routes and DNS settings are configured, and which route Windows selects for a destination.

Think only WARP is running? RouteDoctor can surface NetBird's background service separately from its connection state and the routes associated with its adapter. Pick a destination to see where the local route leads.

![RouteDoctor showing a sample NetBird and WARP setup](docs/preview-screenshot.png)

## Try it

The browser build opens a simulated NetBird and WARP incident. Select **Inspect destination** to see why Wi-Fi takes precedence, then select the NetBird node to see what the client reports. The case selector also includes a more-specific route and a DNS policy change. Use **Open report** to load an exported JSON report. File contents stay in the browser.

[Watch the sample walkthrough](docs/preview-walkthrough.webm).

Run from source with Node.js 24, npm, stable Rust, Microsoft C++ Build Tools, and WebView2 on Windows 11 x64. See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```powershell
npm ci
npm run desktop
```

Use `npm run dev` for the browser demo or `npm run build` to generate the static site in `dist`. Use `npm run bundle` on Windows to package the NSIS installer. A local build is unsigned unless an Authenticode signing setup is configured.

## What RouteDoctor observes

- Windows adapter state and matching IP routes, including route and interface metrics.
- Windows' currently selected route and source address for user-selected destinations.
- Configured Windows DNS adapter settings and effective name resolution policies, when accessible.
- NetBird and WARP background service state and available read-only client status. Adapter association uses interface names and descriptions and is labeled as inferred.
- Optional TCP checks for the exact host and port requested. HTTP(S) URLs supply the port. There is no HTTP request, TLS handshake, or service identification.

A Windows route lookup describes RouteDoctor's local route decision. It does not verify a particular application's path, the path inside a VPN provider, or whether a firewall caused a timeout. Coverage depends on the Windows and client versions. See [the validation checklist](docs/preview-validation.md).

To compare a working and failing connection, test the destination and select **Pin baseline**. Reproduce the problem, refresh, then test the same destination and port. **Before and after** shows the route and DNS differences and both connection results. Save or export the report to keep the comparison.

Network changes stay in memory until you save a snapshot. The desktop app stores saved reports in its app data folder and provides deletion through **Saved**. Export redacts names and IPs by default. Review the preview before sharing. There is no account or telemetry.

## Contribute

See [CONTRIBUTING.md](CONTRIBUTING.md) for tests, collector guidance, and reporting a new case. Source is MIT licensed.
