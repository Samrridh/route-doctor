# RouteDoctor 0.1.0 Explorer Preview

A Windows desktop map for inspecting background VPN services, local route decisions, and DNS configuration.

- NetBird and Cloudflare WARP appear even when their graphical clients are closed, when Windows reports their services. Service and connection states are displayed separately.
- Client details show NetBird DNS groups and WARP split tunnel rules and DNS fallback domains where the client reports them.
- Inspect the IPv4 and IPv6 addresses assigned to each Windows adapter. A unique match with NetBird’s reported address gives the map stronger evidence for that association.
- Inspect a destination by hostname, address, or URL. RouteDoctor shows Windows' route selection and competing routes. Use **Test TCP** to check a supplied port.
- Watch a chosen target while the app is open. Save an observation locally or export a redacted report for someone else to open in a browser.
- The browser demo includes three simulated cases. Try an overlapping subnet, a more-specific route, and a split DNS change.
- The session timeline requires evidence from both observations before reporting a configuration change, so a collector failure does not appear as a removed route.
- Pin a baseline before reproducing a problem. Route and DNS differences and comparable destination tests stay with the report when saved or shared.
- The main map shows connected clients and interfaces with an active link. Disconnected and unconfirmed items remain inspectable below it. Refresh also updates the last inspected destination's Windows route.

The Windows x64 installer is unsigned. The browser demo is a static site served from the contents of the demo ZIP.

This preview explains local Windows decisions and client-reported state. App-specific VPN rules and the path inside an encrypted tunnel can require additional evidence. See the validation checklist for the scenarios to verify on your setup.
