# Windows explorer preview validation

Use an ordinary Windows user account on Windows 11 x64. For VPN-specific scenarios, use a test machine and a private service you control. Record the Windows build, VPN versions, observed outcome, and any collector warnings.

The local 0.1.0 preview was exercised with both services running, NetBird 0.79.0 idle, and WARP disconnected in Traffic and DNS mode. The packaged app distinguished service state from client connection state, looked up a real Windows route, connected to a local TCP listener, and saved, reopened, and deleted a test report. The four browser cases are simulations. Connected coexistence with a private service remains to be verified.

The packaged inspector also matched the installed WARP client's split tunnel and DNS fallback entries and masked them in its export preview. NetBird DNS groups were verified with simulated status because the idle client reported none.

The rebuilt desktop app kept a successful TCP check in a pinned baseline and showed a refusal after its loopback test listener closed. The browser demo replayed a redacted before/after report and retained both outcomes and the route difference.

| Scenario | Expected result |
| --- | --- |
| Neither client installed | The map shows Windows route and DNS evidence. |
| Secondary interfaces | Keep unplugged Ethernet, unrelated WSL and Local Area adapters, and loopback under the collapsed **Show more** disclosure. Use **Inspect** on `::1` to move the selected loopback interface onto the graph. |
| NetBird connected, GUI closed | NetBird remains visible with the running service and separately reported connection state. |
| NetBird daemon running but idle | The UI does not equate the running daemon with a connected tunnel. |
| WARP DNS-only mode | The inspector identifies DNS-only mode when reported and avoids claiming it carries general IP traffic. |
| Client-reported policies | Compare the component inspector with `warp-cli settings` and `netbird status --json`. WARP split tunnel rules and fallback domains appear separately from NetBird DNS groups. A shared report preserves the policy types while masking the addresses and names. |
| Windows adapter addresses | Select an active adapter and verify its assigned IPv4 and IPv6 addresses. Export a redacted report and confirm that the addresses became aliases. The packaged app passed this check locally. The connected NetBird address match is covered by fixtures here. |
| NetBird and WARP working together | Both are visible, with no conflict inferred from coexistence. |
| Matching subnet on two interfaces | Select a known address and compare RouteDoctor with `Find-NetRoute -RemoteIPAddress <address>`. Check the reported prefix and interface metric. |
| More-specific route with a higher metric | The Windows selection controls the outcome. Compare both prefixes and the combined metrics. |
| WARP connects while the default route stays on Wi-Fi | Inspect the same address before and after connecting WARP. The selected interface changes when a more specific WARP route covers the address. The **WARP before and after** sample illustrates this result. |
| Effective DNS policy changes | The timeline records a change, and the DNS inspector lists the resulting configuration or an explicit collector error. |
| Explicit TCP test | Use one known listening port and one closed port. Confirm that the outcomes are shown without attributing a timeout to a specific device. |
| Snapshot and report | Save and reopen a live snapshot. Download a redacted report and load it in the browser demo. Confirm the topology and probe results are present and machine identifiers are absent. |
| Baseline comparison | Test a controlled service, select **Changes → Pin before**, stop the service, and select **Compare now**. Compare the outcome side by side. Export and reopen the redacted comparison, and check that both observations use consistent aliases. |
| Native window | At startup, check the 1200 × 740 logical-pixel window, white arrow tile with a black arrow, and matching caption and header colors. Check the same window in light and dark mode, Windows Snap, and the minimum size. |
| Client data unavailable | Available Windows evidence remains visible. A failed collector is reported without adding a configuration change to the timeline. |

Publish a Windows installer, SHA-256 checksum, signing status, browser demo, and a short recording of the background-service scenario. Document the actual environments tested before promoting the preview.

After `npm run bundle` succeeds on Windows, run `pwsh -NoProfile -File scripts/prepare-preview.ps1`. It stages the installer, checksum, demo and walkthrough in `release/`, verifies the installer copy and ZIP contents, and prints the installer’s signing status. The Windows CI job uses the same script.

To host the static browser demo on GitHub Pages, select **GitHub Actions** as the publishing source in the repository Pages settings, then run **Publish the browser demo** from `main`. The workflow uploads the Vite build from `dist`, which contains synthetic sample data and reads imported reports locally in the browser.
