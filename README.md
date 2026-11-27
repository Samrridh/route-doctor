# <img src="public/route-doctor.svg" width="32" alt="" /> RouteDoctor

A Windows network explorer that shows which VPN services are running, what routes and DNS settings are configured, and which route Windows selects for a destination.

## Try it

Run `npm ci` and `npm run dev` to open the browser demo. In **Sample setup**, choose **WARP before and after**. Select **Inspect destination** to see how WARP takes over the route to `1.0.0.1` while Wi-Fi keeps the default route and NetBird stays connected. Open **Changes** to compare the selected interface, DNS configuration, and TCP result side by side. Use **Reports → Export report** to download a redacted copy, then open it with **Reports → Open report**. File contents stay in the browser.

The sample selector also includes overlapping subnets, a more-specific NetBird route, and a DNS policy change.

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

In Live, enter a destination and select **Inspect**. Open **Changes → Pin before**, change the network setup, and select **Compare now**. To include TCP reachability, run **Details → Test TCP** before pinning. **Show more** below the graph lists secondary interfaces, including disconnected physical adapters and unrelated virtual links.

Network changes stay in memory until you save a snapshot. The desktop app stores saved reports in its app data folder and provides deletion through **Reports**. Export redacts names and IPs by default. Review the preview before sharing. There is no account or telemetry.

## Contribute

See [CONTRIBUTING.md](CONTRIBUTING.md) for tests, collector guidance, and reporting a new case. Source is MIT licensed.
