import type { AddressResult, Component } from './model';

function ip(input: string): { bits: number; value: bigint } | null {
  if (!input.includes(':')) {
    const octets = input.split('.');
    if (octets.length !== 4 || octets.some((octet) => !/^\d{1,3}$/.test(octet) || Number(octet) > 255)) return null;
    return { bits: 32, value: octets.reduce((value, octet) => (value << 8n) + BigInt(octet), 0n) };
  }
  if (!/^[a-f\d:.]+$/i.test(input)) return null;
  try {
    // URL's IPv6 parser validates the literal and normalizes IPv4-mapped addresses.
    const canonical = new URL('http://[' + input + ']').hostname.slice(1, -1);
    const [head, tail] = canonical.split('::');
    const first = head ? head.split(':') : [];
    const last = tail ? tail.split(':') : [];
    const groups = tail === undefined ? first : [...first, ...Array<string>(8 - first.length - last.length).fill('0'), ...last];
    return { bits: 128, value: groups.reduce((value, group) => (value << 16n) + BigInt('0x' + group), 0n) };
  } catch {
    return null;
  }
}

export function warpRuleMatches(warp: Component, host: string, address?: AddressResult) {
  const normalizedHost = host.toLowerCase().replace(/\.$/, '');
  const resolved = address ? ip(address.address) : null;
  return warp.splitTunnel?.entries.filter((entry) => {
    const [network, prefix, ...extra] = entry.split('/');
    const rule = ip(network);
    if (rule) {
      const length = prefix === undefined ? rule.bits : /^\d{1,3}$/.test(prefix) ? Number(prefix) : -1;
      if (!resolved || resolved.bits !== rule.bits || length < 0 || length > rule.bits || extra.length) return false;
      const shift = BigInt(rule.bits - length);
      return resolved.value >> shift === rule.value >> shift;
    }
    if (prefix !== undefined) return false;
    const domain = entry.toLowerCase().replace(/\.$/, '');
    return domain.startsWith('*.') ? normalizedHost.endsWith(domain.slice(1)) : normalizedHost === domain;
  }) ?? [];
}
