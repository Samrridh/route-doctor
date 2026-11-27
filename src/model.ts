export type MediaState = 'connected' | 'disconnected' | 'unknown';
export type Adapter = {
  index: number; name: string; description: string; kind: string; up: boolean;
  hardware?: boolean; mediaState?: MediaState; addresses?: string[];
};
export type Route = { interfaceIndex: number; prefix: string; nextHop: string | null; routeMetric: number | null; interfaceMetric: number | null };
export type Component = {
  id: string; name: string; service: string; status: string; mode: string | null;
  networks: string[]; peerSummary: string | null; interfaces: number[]; sources: string[];
  splitTunnel?: { mode: 'include' | 'exclude'; entries: string[] };
  fallbackDomains?: string[];
  dnsGroups?: { domains: string[]; servers: string[]; enabled: boolean }[];
  adapterAddressMatch?: boolean;
};
export type DnsPolicy = { namespace: string; servers: string[] };
export const evidenceSections = ['components', 'adapters', 'routes', 'policies', 'resolvers'] as const;
type EvidenceSection = (typeof evidenceSections)[number];
export type Snapshot = {
  time: number; components: Component[]; adapters: Adapter[]; routes: Route[];
  policies: DnsPolicy[]; resolvers: { interfaceIndex: number; servers: string[] }[]; issues: string[];
  unavailable?: EvidenceSection[];
};
export type AddressResult = {
  address: string; family: number; selected: Route | null; source: string | null;
  alternatives: Route[]; decision: string; lookupError: string | null; tcp: string | null;
};
export type Inspection = {
  time: number; host: string; port: number | null; dnsError: string | null; truncated: boolean;
  addresses: AddressResult[];
};
export type Change = { time: number; label: string };
export type Baseline = { snapshot: Snapshot; inspection: Inspection | null };
export type Report = {
  version: 1; snapshot: Snapshot; inspection: Inspection | null; changes: Change[];
  expected: number | null; sample: boolean; redacted: boolean;
  baseline?: Baseline;
};

export const metric = (route: Route) => route.routeMetric === null || route.interfaceMetric === null
  ? 'Unknown' : String(route.routeMetric + route.interfaceMetric);

export function networkView(snapshot: Snapshot, inspection: Inspection | null) {
  const clients = snapshot.components.filter((client) => client.status === 'Connected');
  const associated = new Set(clients.flatMap((client) => client.interfaces));
  const selected = new Set(inspection?.addresses.flatMap(({ selected }) => selected ? [selected.interfaceIndex] : []));
  const adapters = snapshot.adapters.filter((adapter) => {
    if (adapter.mediaState === 'disconnected') return false;
    if (selected.has(adapter.index)) return true;
    if (!adapter.up || adapter.kind === 'Loopback') return false;
    if (associated.has(adapter.index)) return true;
    if (adapter.hardware !== undefined) return adapter.hardware && adapter.mediaState === 'connected';
    return adapter.kind === 'Wi-Fi' || snapshot.routes.some((route) =>
      route.interfaceIndex === adapter.index && route.prefix.endsWith('/0'));
  });
  const visible = new Set(adapters.map(({ index }) => index));
  return {
    clients, adapters, selected,
    otherAdapters: snapshot.adapters.filter(({ index }) => !visible.has(index)).sort((a, b) =>
      Number(b.hardware === true) - Number(a.hardware === true) ||
      Number(!!b.addresses?.length) - Number(!!a.addresses?.length)),
    otherClients: snapshot.components.filter((client) => client.status !== 'Connected'),
  };
}

export function linkState(adapter: Adapter) {
  if (adapter.mediaState === 'disconnected') return 'Disconnected';
  if (!adapter.up) return 'Down';
  if (adapter.hardware === false) return 'Virtual link up';
  return adapter.mediaState === 'connected' ? 'Connected' : 'Link up';
}

export function policyMatches(host: string, scope: string) {
  if (!host || host.includes(':') || /^\d{1,3}(\.\d{1,3}){3}$/.test(host)) return false;
  const name = host.toLowerCase().replace(/\.$/, '');
  const zone = scope.toLowerCase().replace(/\.$/, '');
  return scope === '.' || (zone.startsWith('.') ? name === zone.slice(1) || name.endsWith(zone) : name === zone);
}

export function overlappingRoutes(item: AddressResult) {
  const selected = item.selected;
  if (!selected || selected.prefix.endsWith('/0')) return [];
  // Both the selected route and these candidates already contain the same IP.
  return item.alternatives.filter((route) => route.interfaceIndex !== selected.interfaceIndex && !route.prefix.endsWith('/0'));
}

export function inspectionChanged(before: Inspection, after: Inspection) {
  if (before.host !== after.host || before.port !== after.port) return false;
  const signature = (data: Inspection) => JSON.stringify([data.dnsError, data.truncated,
    data.addresses.map(({ address, selected, source, lookupError }) =>
      JSON.stringify([address, selected, source, lookupError])).sort()]);
  if (signature(before) !== signature(after)) return true;
  return after.addresses.some(({ address, tcp }) => {
    const previous = before.addresses.find((item) => item.address === address);
    return tcp !== null && previous?.tcp != null && tcp !== previous.tcp;
  });
}

function evidenceKey(item: unknown) {
  return JSON.stringify(item, (_, value: unknown) => {
    if (!value || typeof value !== 'object' || Array.isArray(value)) return value;
    return Object.fromEntries(Object.entries(value).sort(([left], [right]) => left.localeCompare(right)));
  });
}

export function changesBetween(before: Snapshot, after: Snapshot): Change[] {
  const signatures = (values: unknown[]) => values.map(evidenceKey).sort().join('\n');
  const addressCoverage = [...before.adapters, ...after.adapters].every((adapter) => adapter.addresses !== undefined);
  const sectionsIn = (snapshot: Snapshot, key: EvidenceSection) => key === 'adapters' && !addressCoverage
    ? snapshot.adapters.map(({ index, name, description, kind, up }) => ({ index, name, description, kind, up }))
    : key === 'components' && !addressCoverage
      ? snapshot.components.map(({ id, name, service, status, mode, networks, peerSummary, splitTunnel, fallbackDomains, dnsGroups }) =>
        ({ id, name, service, status, mode, networks, peerSummary, splitTunnel, fallbackDomains, dnsGroups }))
    : snapshot[key];
  const categories: { name: string; sections: EvidenceSection[] }[] = [
    { name: 'VPN service or client state changed', sections: ['components'] },
    { name: 'Network interfaces changed', sections: ['adapters'] },
    { name: 'Windows routing table changed', sections: ['routes'] },
    { name: 'Windows DNS settings changed', sections: ['policies', 'resolvers'] },
  ];
  const unavailable = new Set([...(before.unavailable ?? []), ...(after.unavailable ?? [])]);
  return categories.filter(({ sections }) => sections.some((section) =>
    !unavailable.has(section) && signatures(sectionsIn(before, section)) !== signatures(sectionsIn(after, section))))
    .map(({ name }) => ({ time: after.time, label: name }));
}

export function evidenceDifference<T>(before: readonly T[], after: readonly T[]) {
  const missingFrom = (items: readonly T[], comparison: readonly T[]) => {
    const observed = new Set(comparison.map(evidenceKey));
    return items.filter((item) => !observed.has(evidenceKey(item)));
  };
  return { before: missingFrom(before, after), after: missingFrom(after, before) };
}

export function compareEvidence(before: Snapshot, after: Snapshot) {
  const section = <K extends 'routes' | 'policies' | 'resolvers'>(key: K) => {
    if (before.unavailable?.includes(key) || after.unavailable?.includes(key)) return null;
    return evidenceDifference<Snapshot[K][number]>(before[key], after[key]);
  };
  return { routes: section('routes'), policies: section('policies'), resolvers: section('resolvers') };
}

const timestamp = Date.UTC(2026, 0, 12, 10, 16);
const wifiRoute: Route = { interfaceIndex: 4, prefix: '192.168.50.0/24', nextHop: null, routeMetric: 5, interfaceMetric: 15 };
const netbirdRoute: Route = { interfaceIndex: 17, prefix: '192.168.50.0/24', nextHop: null, routeMetric: 10, interfaceMetric: 25 };
const warpRoute: Route = { interfaceIndex: 23, prefix: '0.0.0.0/0', nextHop: null, routeMetric: 0, interfaceMetric: 5 };

export const sample: Report = {
  version: 1, sample: true, redacted: false, expected: 17,
  snapshot: {
    time: timestamp,
    components: [
      { id: 'netbird', name: 'NetBird', service: 'Running', status: 'Connected', mode: null,
        networks: ['192.168.50.0/24'], peerSummary: '1 of 2 peers connected', interfaces: [17],
        sources: ['Windows Service Control Manager', 'NetBird CLI status', 'Adapter name match (inferred association)'] },
      { id: 'warp', name: 'Cloudflare WARP', service: 'Running', status: 'Connected', mode: 'Traffic and DNS',
        networks: [], peerSummary: null, interfaces: [23],
        sources: ['Windows Service Control Manager', 'WARP CLI status', 'WARP CLI settings', 'Adapter name match (inferred association)'] },
    ],
    adapters: [
      { index: 4, name: 'Wi-Fi', description: 'Physical network adapter', kind: 'Wi-Fi', up: true, hardware: true, mediaState: 'connected', addresses: ['192.168.50.21/24'] },
      { index: 17, name: 'NetBird Tunnel', description: 'NetBird virtual adapter', kind: 'Tunnel', up: true, hardware: false, mediaState: 'connected', addresses: ['100.64.0.48/16'] },
      { index: 23, name: 'Cloudflare WARP', description: 'Cloudflare virtual adapter', kind: 'Tunnel', up: true, hardware: false, mediaState: 'connected' },
      { index: 25, name: 'Ethernet', description: 'Physical network adapter', kind: 'Ethernet', up: false, hardware: true, mediaState: 'disconnected' },
      { index: 27, name: 'vEthernet (WSL)', description: 'Virtual network adapter', kind: 'Ethernet', up: true, hardware: false, mediaState: 'connected' },
    ],
    routes: [wifiRoute, netbirdRoute, warpRoute],
    policies: [{ namespace: '.home.example', servers: ['100.64.0.10'] }],
    resolvers: [{ interfaceIndex: 23, servers: ['127.0.2.2'] }],
    issues: [],
  },
  inspection: {
    time: timestamp, host: 'nas.home.example', port: 22, dnsError: null, truncated: false,
    addresses: [{
      address: '192.168.50.12', family: 4, selected: wifiRoute, source: '192.168.50.21',
      alternatives: [netbirdRoute, warpRoute],
      decision: 'The Wi-Fi and NetBird routes match equally specific prefixes. Windows selected Wi-Fi because its combined metric is lower.',
      lookupError: null, tcp: 'Timed out',
    }],
  },
  changes: [
    { time: timestamp - 24000, label: 'NetBird background service detected' },
    { time: timestamp - 12000, label: 'Windows routing table changed' },
    { time: timestamp, label: 'TCP check timed out' },
  ],
};

export function reportName(report: Report) {
  return report.sample ? 'Sample setup' : report.inspection?.host ?? 'Network snapshot';
}

const workingNetBird = { ...netbirdRoute, prefix: '192.168.50.12/32' };
const specificRouteSample: Report = {
  ...sample, expected: 17,
  snapshot: { ...sample.snapshot, routes: [wifiRoute, workingNetBird, warpRoute] },
  inspection: {
    time: timestamp, host: 'nas.home.example', port: 22, dnsError: null, truncated: false,
    addresses: [{
      address: '192.168.50.12', family: 4, selected: workingNetBird, source: '100.64.0.48',
      alternatives: [wifiRoute, warpRoute],
      decision: 'The NetBird host route matches this address more specifically than the Wi-Fi subnet, even with a higher combined metric.',
      lookupError: null, tcp: 'Connected',
    }],
  },
  changes: [{ time: timestamp, label: 'Windows routing table changed' }],
  baseline: { snapshot: { ...sample.snapshot, time: timestamp - 12000 },
    inspection: sample.inspection && { ...sample.inspection, time: timestamp - 12000 } },
};

const dnsSample: Report = {
  ...sample, expected: null,
  snapshot: {
    ...sample.snapshot,
    components: sample.snapshot.components.map((c) => c.id === 'warp'
      ? { ...c, mode: 'DNS only', fallbackDomains: ['printer.home.example'] }
      : { ...c, dnsGroups: [{ domains: ['home.example'], servers: ['100.64.0.10:53'], enabled: true }] }),
    routes: [wifiRoute, netbirdRoute],
    policies: [{ namespace: '.home.example', servers: ['127.0.2.2'] }],
  },
  inspection: {
    time: timestamp, host: 'nas.home.example', port: 22, dnsError: 'Windows could not resolve this hostname.',
    addresses: [], truncated: false,
  },
  changes: [{ time: timestamp, label: 'Windows DNS settings changed' }],
};

const publicIp = '1.0.0.1';
const defaultWiFi: Route = { ...wifiRoute, prefix: '0.0.0.0/0', nextHop: '192.168.50.1' };
const warpSpecific: Route = { ...warpRoute, prefix: '0.0.0.0/5' };
const beforeWarp: Snapshot = {
  ...sample.snapshot, time: timestamp - 12000,
  routes: [defaultWiFi, netbirdRoute],
  resolvers: [{ interfaceIndex: 4, servers: ['192.168.50.1'] }],
  components: sample.snapshot.components.map((client) =>
    client.id === 'warp' ? { ...client, status: 'Disconnected' } : client),
  adapters: sample.snapshot.adapters.map((adapter) =>
    adapter.index === 23 ? { ...adapter, up: false, mediaState: 'disconnected' } : adapter),
};
const warpBeforeInspection: Inspection = {
  time: beforeWarp.time, host: publicIp, port: 443, dnsError: null, truncated: false,
  addresses: [{ address: publicIp, family: 4, selected: defaultWiFi, source: '192.168.50.21',
    alternatives: [], decision: 'Windows selected the Wi-Fi default route.', lookupError: null, tcp: 'Connected' }],
};
const warpComparisonSample: Report = {
  ...sample, expected: null,
  snapshot: {
    ...sample.snapshot, routes: [defaultWiFi, netbirdRoute, warpSpecific],
    components: sample.snapshot.components.map((client) => client.id === 'warp'
      ? { ...client, splitTunnel: { mode: 'include', entries: ['1.0.0.0/24'] } } : client),
  },
  inspection: {
    ...warpBeforeInspection, time: timestamp,
    addresses: [{ ...warpBeforeInspection.addresses[0], selected: warpSpecific, source: null,
      alternatives: [defaultWiFi], decision: 'WARP has a more-specific route for this address than the Wi-Fi default route.' }],
  },
  changes: [{ time: timestamp, label: 'Cloudflare WARP connected and the destination route changed' }],
  baseline: { snapshot: beforeWarp, inspection: warpBeforeInspection },
};

export const demos = [
  { title: 'Overlapping subnets', report: sample },
  { title: 'More-specific route', report: specificRouteSample },
  { title: 'DNS policy change', report: dnsSample },
  { title: 'WARP before and after', report: warpComparisonSample },
];
