import assert from 'node:assert/strict';
import { test } from 'node:test';
import { changesBetween, compareEvidence, demos, inspectionChanged, linkState, networkView, overlappingRoutes, policyMatches, sample } from '../src/model.ts';
import { importReport, parseReport, redact } from '../src/reports.ts';
import { warpRuleMatches } from '../src/warpPolicy.ts';

test('the graph hides unrelated virtual links until Windows selects one', () => {
  const { snapshot, inspection } = structuredClone(sample);
  const spare = { ...snapshot.adapters.at(-1), index: 29, name: 'Local Area Connection* 2' };
  snapshot.adapters.push(spare);
  const first = networkView(snapshot, inspection);
  assert.deepEqual(first.adapters.map(({ index }) => index), [4, 17, 23]);
  assert.deepEqual(first.otherAdapters.map(linkState), ['Disconnected', 'Virtual link up', 'Virtual link up']);
  inspection.addresses[0].selected.interfaceIndex = 27;
  assert.deepEqual(networkView(snapshot, inspection).adapters.map(({ index }) => index), [4, 17, 23, 27]);
  const old = structuredClone(sample);
  old.snapshot.adapters = old.snapshot.adapters.map(({ hardware, mediaState, ...adapter }) => adapter);
  assert.deepEqual(networkView(parseReport(old).snapshot, null).adapters.map(({ index }) => index), [4, 17, 23]);
  const redacted = parseReport(redact(sample));
  assert.deepEqual(networkView(redacted.snapshot, redacted.inspection).adapters.map(({ index }) => index), [4, 17, 23]);
});

test('WARP rule matches distinguish address families, CIDR ranges, and wildcard subdomains', () => {
  const warp = { ...sample.snapshot.components[1], splitTunnel: {
    mode: 'exclude', entries: ['1.0.0.0/24', '2001:db8::/32', '*.example.com', 'exact.example.net', '::ffff:192.0.2.1'],
  } };
  const result = (address) => ({ ...sample.inspection.addresses[0], address });
  assert.deepEqual(warpRuleMatches(warp, 'a.b.Example.COM.', result('1.0.0.7')), ['1.0.0.0/24', '*.example.com']);
  assert.deepEqual(warpRuleMatches(warp, 'example.com', result('1.0.1.7')), []);
  assert.deepEqual(warpRuleMatches(warp, 'exact.example.net', result('2001:0DB8:0:1::5')), ['2001:db8::/32', 'exact.example.net']);
  assert.deepEqual(warpRuleMatches(warp, 'example.net', result('::ffff:c000:201')), ['::ffff:192.0.2.1']);
});

test('the WARP demo changes the selected interface without changing the default route', () => {
  const { baseline, inspection, snapshot } = demos.find(({ title }) => title === 'WARP before and after').report;
  assert.deepEqual(baseline.snapshot.routes.filter((route) => route.prefix.endsWith('/0')),
    snapshot.routes.filter((route) => route.prefix.endsWith('/0')));
  assert.equal(baseline.inspection.addresses[0].selected.interfaceIndex, 4);
  assert.equal(inspection.addresses[0].selected.interfaceIndex, 23);
  assert.ok(inspectionChanged(baseline.inspection, inspection));
});

test('sample distinguishes route overlap from a default route', () => {
  const result = sample.inspection.addresses[0];
  assert.equal(result.selected.interfaceIndex, 4);
  assert.deepEqual(overlappingRoutes(result).map((r) => r.interfaceIndex), [17]);
});

test('refresh distinguishes a new route from an untested port', () => {
  const before = sample.inspection;
  const after = structuredClone(before);
  after.addresses[0].tcp = null;
  assert.equal(inspectionChanged(before, after), false);
  after.addresses[0].tcp = 'Connected';
  assert.equal(inspectionChanged(before, after), true);
  after.addresses[0].tcp = null;
  after.addresses[0].selected = after.addresses[0].alternatives[0];
  assert.equal(inspectionChanged(before, after), true);
});

test('DNS suffix matching observes label boundaries and excludes IP literals', () => {
  assert.ok(policyMatches('nas.home.example.', '.home.example'));
  assert.ok(!policyMatches('nothome.example', '.home.example'));
  assert.ok(!policyMatches('192.168.1.2', '.'));
  assert.ok(!policyMatches('2001:db8::1', '.'));
});

test('redacted report keeps route relationships and removes identifying data', async () => {
  const report = redact(sample);
  const json = JSON.stringify(report);
  for (const identifier of ['nas.home.example', '192.168.50.12', '192.168.50.0', '100.64.0.10', '127.0.2.2', 'Physical network adapter']) {
    assert.ok(!json.includes(identifier));
  }
  assert.equal(report.inspection.addresses[0].selected.interfaceIndex, 4);
  assert.equal(report.inspection.addresses[0].alternatives[0].prefix, report.inspection.addresses[0].selected.prefix);
  assert.deepEqual(await importReport(new File([json], 'report.json')), report);
});

test('rejects malformed report and duplicate map keys', () => {
  assert.throws(() => parseReport({ ...sample, version: 2 }), /Unsupported/);
  assert.throws(() => parseReport({ ...sample, snapshot: { ...sample.snapshot, adapters: [sample.snapshot.adapters[0], sample.snapshot.adapters[0]] } }), /duplicate/);
});

test('session detects a background state transition without treating list order as a change', () => {
  const before = sample.snapshot;
  const routes = [...before.routes].reverse();
  assert.deepEqual(changesBetween(before, { ...before, routes }), []);
  const components = before.components.map((c) => c.id === 'netbird' ? { ...c, service: 'Stopped' } : c);
  assert.deepEqual(changesBetween(before, { ...before, components, routes }).map((change) => change.label),
    ['VPN service or client state changed']);
});

test('a failed collector is not a network change, while an observed empty result is', () => {
  const before = sample.snapshot;
  const missing = { ...before, routes: [], policies: [], unavailable: ['routes', 'policies'] };
  assert.deepEqual(changesBetween(before, missing), []);
  assert.deepEqual(changesBetween(missing, before), []);
  assert.deepEqual(changesBetween(before, { ...missing, unavailable: [] }).map(({ label }) => label), [
    'Windows routing table changed',
    'Windows DNS settings changed',
  ]);
  assert.deepEqual(changesBetween(before, { ...missing, resolvers: [] }).map(({ label }) => label), [
    'Windows DNS settings changed',
  ]);
  const report = redact({ ...sample, snapshot: missing });
  assert.deepEqual(parseReport(report).snapshot.unavailable, missing.unavailable);
  assert.throws(() => parseReport({ ...report, snapshot: { ...missing, unavailable: [null] } }), /collector coverage/);
});

test('client policy details reopen when redacted and reject malformed report data', () => {
  const original = structuredClone(sample);
  original.snapshot.components[0].dnsGroups = [
    { domains: ['.', 'private.home.example'], servers: ['172.16.40.53:53'], enabled: true },
  ];
  original.snapshot.components[1].splitTunnel = { mode: 'exclude', entries: ['172.16.40.0/24', '*.private.home.example'] };
  original.snapshot.components[1].fallbackDomains = ['private.home.example'];
  const shared = parseReport(redact(parseReport(original)));
  assert.equal(shared.snapshot.components[1].splitTunnel.mode, 'exclude');
  assert.deepEqual(shared.snapshot.components[0].dnsGroups[0].domains, ['.', 'DNS namespace 1']);
  assert.ok(!JSON.stringify(shared).includes('private.home.example'));
  assert.ok(!JSON.stringify(shared).includes('172.16.40'));
  original.snapshot.components[1].splitTunnel.entries = null;
  assert.throws(() => parseReport(original), /client policy evidence/);
});

test('adapter addresses share aliases with source addresses and reject arbitrary prefix suffixes', () => {
  const original = structuredClone(sample);
  original.snapshot.routes[0].prefix = '192.0.2.0/contact-5550167';
  const shared = parseReport(redact(parseReport(original)));
  assert.ok(!JSON.stringify(shared).includes('5550167'));
  assert.ok(!JSON.stringify(shared).includes('100.64.0.48'));
  assert.equal(shared.snapshot.adapters[0].addresses[0],
    shared.inspection.addresses[0].source + '/24');
  assert.ok(!shared.snapshot.routes[0].prefix.includes('/'));
  const before = original.snapshot;
  const missing = { ...before, adapters: before.adapters.map(({ addresses, ...adapter }) => adapter) };
  assert.deepEqual(changesBetween(before, missing), []);
  const observed = { ...before, adapters: before.adapters.map((adapter) => ({
    ...adapter, addresses: adapter.addresses ?? [],
  })) };
  const changed = { ...observed, adapters: observed.adapters.map((adapter, index) =>
    index === 0 ? { ...adapter, addresses: ['192.0.2.21/24'] } : adapter) };
  assert.deepEqual(changesBetween(observed, changed).map(({ label }) => label), ['Network interfaces changed']);
});

test('a shared baseline retains route differences and the same destination identity', () => {
  const original = structuredClone(demos[1].report);
  const exported = parseReport(redact(parseReport(original)));
  assert.ok(exported.baseline);
  assert.equal(exported.baseline.inspection.host, exported.inspection.host);
  assert.equal(exported.baseline.inspection.addresses[0].address, exported.inspection.addresses[0].address);
  assert.equal(exported.baseline.inspection.addresses[0].tcp, 'Timed out');
  assert.equal(exported.inspection.addresses[0].tcp, 'Connected');
  const { routes } = compareEvidence(exported.baseline.snapshot, exported.snapshot);
  assert.equal(routes.before.length, 1);
  assert.equal(routes.after.length, 1);
  assert.ok(routes.after[0].prefix.endsWith('/32'));
  original.baseline.inspection.port = 443;
  const different = redact(original);
  assert.notEqual(different.baseline.inspection.host, different.inspection.host);
  const invalid = { ...original, baseline: { ...original.baseline, snapshot: { ...original.baseline.snapshot, unavailable: [null] } } };
  assert.throws(() => parseReport(invalid), /collector coverage/);
});

test('comparison preserves healthy DNS evidence when the route collector is unavailable', () => {
  const before = sample.snapshot;
  const after = { ...before, routes: [], policies: [], unavailable: ['routes'] };
  const diff = compareEvidence(before, after);
  assert.equal(diff.routes, null);
  assert.deepEqual(diff.policies, { before: before.policies, after: [] });
  assert.deepEqual(diff.resolvers, { before: [], after: [] });
  const reordered = before.routes.map((route) => Object.fromEntries(Object.entries(route).reverse()));
  assert.deepEqual(compareEvidence(before, { ...before, routes: reordered }).routes, { before: [], after: [] });
});
