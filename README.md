![RouteDoctor on Windows showing Cloudflare WARP connected, Wi‑Fi active, and the Windows routing inspector](docs/routedoctor-live.webp)

# <img src="public/route-doctor.svg" width="32" alt="" /> RouteDoctor

**See which route Windows picks for a destination and what changes when you connect a VPN.**

RouteDoctor brings Windows routing, DNS, Cloudflare WARP, and NetBird into one read-only network explorer. Inspect a hostname, IP address, or URL to see the selected interface and matching route. Pin a result before changing your setup, then compare the same destination afterward.

[Download for Windows](https://github.com/Samrridh/route-doctor/releases) · [Run from source](#run-from-source) · [Contributing](CONTRIBUTING.md)

## What you can do

- **See the connected network.** The graph surfaces active network links and connected VPNs. Open **Show more** for disconnected Ethernet, WSL, and other secondary adapters.
- **Explain a route.** See the selected interface, matching prefix, alternate routes, and available WARP split-tunnel evidence. Run a separate TCP test when you need to check reachability.
- **Compare and share.** Pin a before snapshot, compare it after a change, and export a redacted report that someone else can open in the browser demo.

## Try the WARP example

In **Sample setup**, choose **WARP before and after** and select **Inspect destination**. The sample shows Windows choosing WARP for `1.0.0.1` while Wi‑Fi keeps the default route and NetBird stays connected. Open **Changes** to compare both observations side by side.

The sample selector also includes overlapping subnets, a more-specific NetBird route, and a DNS policy change.

## Run from source

The desktop app targets Windows 11 x64 and uses Node.js 24, npm, stable Rust, Microsoft C++ Build Tools, and WebView2. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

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
