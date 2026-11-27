import type { Inspection, Report, Route, Snapshot } from './model';
import { evidenceSections } from './model.ts';

const LIMIT = 2 * 1024 * 1024;
type Guard = (value: unknown) => boolean;
const string: Guard = (value) => typeof value === 'string' && value.length <= 2048;
const number: Guard = (value) => typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
const time: Guard = (value) => number(value) && Number(value) <= 8.64e15;
const bool: Guard = (value) => typeof value === 'boolean';
const nullable = (check: Guard): Guard => (value) => value === null || check(value);
const list = (check: Guard, max = 4096): Guard => (value) => Array.isArray(value) && value.length <= max && value.every(check);
const record = (shape: Record<string, Guard>): Guard => (value) => {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return false;
  return Object.entries(shape).every(([key, check]) => Object.hasOwn(value, key) && check((value as Record<string, unknown>)[key]));
};
const strings = list(string);
const route = record({ interfaceIndex: number, prefix: string, nextHop: nullable(string), routeMetric: nullable(number), interfaceMetric: nullable(number) });
const snapshot = record({
  time,
  components: list(record({ id: string, name: string, service: string, status: string, mode: nullable(string), networks: strings,
    peerSummary: nullable(string), interfaces: list(number), sources: strings }), 32),
  adapters: list(record({ index: number, name: string, description: string, kind: string, up: bool }), 512),
  routes: list(route),
  policies: list(record({ namespace: string, servers: strings })),
  resolvers: list(record({ interfaceIndex: number, servers: strings })), issues: strings,
});
const inspection = record({
  time, host: string, port: nullable((n) => number(n) && Number(n) > 0 && Number(n) <= 65535),
  dnsError: nullable(string), truncated: bool,
  addresses: list(record({ address: string, family: (n) => n === 4 || n === 6,
    selected: nullable(route), source: nullable(string), alternatives: list(route),
    decision: string, lookupError: nullable(string), tcp: nullable(string) }), 8),
});
const validReport = record({
  version: (n) => n === 1, snapshot, inspection: nullable(inspection),
  changes: list(record({ time, label: string }), 200), expected: nullable(number), redacted: bool, sample: bool,
});

function validateSnapshot(data: Snapshot) {
  if (Object.hasOwn(data, 'unavailable') &&
      !list((entry) => evidenceSections.some((section) => section === entry), evidenceSections.length)(data.unavailable)) {
    throw new Error('Report contains invalid collector coverage.');
  }
  const unique = (items: unknown[]) => new Set(items).size === items.length;
  if (!unique(data.adapters.map((a) => a.index)) ||
      !unique(data.components.map((c) => c.id)) ||
      data.components.some((c) => !['netbird', 'warp'].includes(c.id) || !unique(c.interfaces))) {
    throw new Error('Report contains invalid or duplicate component identifiers.');
  }
  for (const component of data.components) {
    const policies: Record<string, Guard> = {
      splitTunnel: record({ mode: (mode) => mode === 'include' || mode === 'exclude', entries: strings }),
      fallbackDomains: strings,
      dnsGroups: list(record({ domains: strings, servers: strings, enabled: bool })),
      adapterAddressMatch: bool,
    };
    if (Object.entries(policies).some(([key, check]) => Object.hasOwn(component, key)
        && !check(component[key as keyof typeof component]))) {
      throw new Error('Report contains invalid client policy evidence.');
    }
  }
  if (data.adapters.some((adapter) =>
    (Object.hasOwn(adapter, 'addresses') && !strings(adapter.addresses)) ||
    (Object.hasOwn(adapter, 'hardware') && !bool(adapter.hardware)) ||
    (Object.hasOwn(adapter, 'mediaState') && !['connected', 'disconnected', 'unknown'].some((state) => state === adapter.mediaState)))) {
    throw new Error('Report contains invalid adapter evidence.');
  }
}

export function parseReport(value: unknown): Report {
  if (!validReport(value)) throw new Error('Unsupported or incomplete RouteDoctor report.');
  const report = value as Report;
  validateSnapshot(report.snapshot);
  if (Object.hasOwn(report, 'baseline')) {
    if (!record({ snapshot, inspection: nullable(inspection) })(report.baseline) || !report.baseline) {
      throw new Error('Report contains an invalid baseline.');
    }
    validateSnapshot(report.baseline.snapshot);
  }
  return report;
}

export async function importReport(file: File) {
  if (file.size > LIMIT) throw new Error('Reports must be 2 MB or smaller.');
  return parseReport(JSON.parse(await file.text()));
}

const labels = (kind: string) => {
  const ids = new Map<string, string>();
  return (value: string) => {
    if (!ids.has(value)) ids.set(value, kind + ' ' + (ids.size + 1));
    return ids.get(value)!;
  };
};

export function redact(report: Report): Report {
  const address = labels('Address');
  const prefix = labels('Prefix');
  const namespace = labels('DNS namespace');
  const tunnelEntry = labels('Tunnel entry');
  const destination = labels('Destination');
  const interfaceName = labels('Interface');
  const anchor = report.snapshot.time;
  const base = Date.UTC(2000, 0, 1);
  const time = (value: number) => Math.max(0, base + Math.round((value - anchor) / 1000) * 1000);
  const ip = (value: string | null) => value === null ? null : address(value);
  const prefixLength = (value: string) => {
    const suffix = /\/(0|[1-9]\d{0,2})$/.exec(value)?.[1];
    return suffix !== undefined && Number(suffix) <= 128 ? '/' + suffix : '';
  };
  const network = (value: string) => prefix(value) + prefixLength(value);
  const adapterAddress = (value: string) => address(value.split('/')[0]) + prefixLength(value);
  const route = (value: Route): Route => ({
    interfaceIndex: value.interfaceIndex, prefix: network(value.prefix), nextHop: ip(value.nextHop),
    routeMetric: value.routeMetric, interfaceMetric: value.interfaceMetric,
  });
  const allow = (value: string | null, permitted: string[]) => value === null ? null : permitted.includes(value) ? value : 'Details hidden';
  const maskSnapshot = (data: Snapshot): Snapshot => ({
      time: time(data.time),
      adapters: data.adapters.map(({ index, up, kind, addresses, hardware, mediaState }) => ({
        index, up, kind: allow(kind, ['Wi-Fi', 'Tunnel', 'Ethernet', 'Loopback', 'PPP', 'Network interface'])!,
        name: interfaceName(String(index)), description: '',
        ...(addresses && { addresses: addresses.map(adapterAddress) }),
        ...(hardware !== undefined && { hardware }),
        ...(mediaState !== undefined && { mediaState }),
      })),
      components: data.components.map((c) => ({
        id: c.id, name: c.id === 'netbird' ? 'NetBird' : 'Cloudflare WARP',
        service: allow(c.service, ['Running', 'Stopped', 'Paused', 'Transitioning', 'Unknown'])!,
        status: allow(c.status, ['Connected', 'Connecting', 'Disconnected', 'Sign-in required', 'Unknown'])!,
        mode: allow(c.mode, ['Traffic and DNS', 'DNS only', 'Traffic only', 'Local proxy', 'Posture only']),
        interfaces: [...c.interfaces], networks: c.networks.map(network), peerSummary: null, sources: [],
        ...(c.adapterAddressMatch && { adapterAddressMatch: true }),
        ...(c.splitTunnel && { splitTunnel: { mode: c.splitTunnel.mode, entries: c.splitTunnel.entries.map(tunnelEntry) } }),
        ...(c.fallbackDomains && { fallbackDomains: c.fallbackDomains.map(namespace) }),
        ...(c.dnsGroups && { dnsGroups: c.dnsGroups.map((group) => ({
          domains: group.domains.map((domain) => domain === '.' ? '.' : namespace(domain)),
          servers: group.servers.map(address), enabled: group.enabled,
        })) }),
      })),
      routes: data.routes.map(route),
      policies: data.policies.map((p) => ({ namespace: namespace(p.namespace), servers: p.servers.map(address) })),
      resolvers: data.resolvers.map((r) => ({ interfaceIndex: r.interfaceIndex, servers: r.servers.map(address) })),
      issues: data.issues.length ? ['Some collectors reported unavailable evidence.'] : [],
      ...(data.unavailable && { unavailable: [...data.unavailable] }),
    });
  const maskInspection = (data: Inspection | null): Inspection | null => data && {
      time: time(data.time), host: destination(JSON.stringify([data.host, data.port])), port: null,
      truncated: data.truncated, dnsError: data.dnsError && 'Name lookup was unsuccessful.',
      addresses: data.addresses.map((item) => ({
        address: address(item.address), family: item.family, source: ip(item.source),
        selected: item.selected && route(item.selected), alternatives: item.alternatives.map(route),
        decision: item.selected ? 'Windows returned the selected route shown here.' : 'Route selection unavailable.',
        tcp: allow(item.tcp, ['Connected', 'Connection refused', 'Timed out']),
        lookupError: item.lookupError && 'Some route evidence was unavailable.',
      })),
    };
  return {
    version: 1, sample: report.sample, redacted: true, expected: report.expected,
    snapshot: maskSnapshot(report.snapshot),
    inspection: maskInspection(report.inspection),
    ...(report.baseline && { baseline: { snapshot: maskSnapshot(report.baseline.snapshot), inspection: maskInspection(report.baseline.inspection) } }),
    changes: report.changes.map((change) => ({
      time: time(change.time),
      label: allow(change.label, ['VPN service or client state changed', 'Network interfaces changed',
        'Windows routing table changed', 'Windows DNS settings changed', 'TCP check timed out',
        'NetBird background service detected', 'Destination result changed'])!,
    })),
  };
}

export function downloadReport(report: Report) {
  const data = JSON.stringify(report, null, 2);
  if (new Blob([data]).size > LIMIT) throw new Error('This report exceeds 2 MB. Try clearing the baseline before exporting.');
  const link = document.createElement('a');
  const url = URL.createObjectURL(new Blob([data], { type: 'application/json' }));
  link.href = url;
  link.download = report.redacted ? 'routedoctor-redacted.json' : 'routedoctor-report.json';
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
