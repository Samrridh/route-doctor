<script lang="ts">
  import { changesBetween, compareEvidence, metric } from './model';
  import type { AddressResult, Baseline, Inspection, Snapshot } from './model';
  import RouteList from './RouteList.svelte';

  let { before, after, inspection, redacted }: {
    before: Baseline; after: Snapshot; inspection: Inspection | null; redacted: boolean;
  } = $props();

  let differences = $derived(compareEvidence(before.snapshot, after));
  let changes = $derived(changesBetween(before.snapshot, after));
  let dnsChanges = $derived((differences.policies?.before.length ?? 0) + (differences.policies?.after.length ?? 0) +
    (differences.resolvers?.before.length ?? 0) + (differences.resolvers?.after.length ?? 0));
  let sameTarget = $derived(before.inspection !== null && inspection !== null &&
    before.inspection.host === inspection.host && before.inspection.port === inspection.port);
  const formatTime = (time: number) => new Date(time).toLocaleTimeString();
  const interfaceLabel = (snapshot: Snapshot, index: number) =>
    snapshot.adapters.find((adapter) => adapter.index === index)?.name ?? 'Interface ' + index;
  const sides = ['before', 'after'] as const;

  function selection(snapshot: Snapshot, item: AddressResult) {
    if (!item.selected) return 'Route unavailable';
    return interfaceLabel(snapshot, item.selected.interfaceIndex) + ' · ' + item.selected.prefix + ' · metric ' + metric(item.selected);
  }
</script>

{#snippet targetObservation(data: Inspection, snapshot: Snapshot)}
  <small class="muted">Lookup {redacted ? 'time masked' : formatTime(data.time)}</small>
  {#if data.dnsError}<div class="fact">{data.dnsError}</div>{/if}
  {#each data.addresses as item}
    <div class="fact">
      <div><strong class="mono">IPv{item.family} · {item.address}</strong>
        <small>{selection(snapshot, item)}</small>
      </div>
      {#if item.tcp}<span>TCP {item.tcp}</span>{/if}
    </div>
  {/each}
  {#if data.truncated}<small class="muted">Some resolved addresses were omitted from this lookup.</small>{/if}
{/snippet}

<div class="comparison inspector-body">
  <div class="snapshot-label muted">
    <span>Baseline {redacted ? '· earlier observation' : '· ' + formatTime(before.snapshot.time)}</span>
    <span>Latest {redacted ? '· later observation' : '· ' + formatTime(after.time)}</span>
  </div>
  {#if before.inspection && inspection && sameTarget}
    <h3>Destination · {inspection.host}{inspection.port ? ' · ' + inspection.port : ''}</h3>
    <div class="comparison-columns">
      <div><h4>Baseline</h4>{@render targetObservation(before.inspection, before.snapshot)}</div>
      <div><h4>Latest</h4>{@render targetObservation(inspection, after)}</div>
    </div>
    <div class="fact"><strong>Windows DNS configuration</strong><span>{dnsChanges ? 'Changed' :
      differences.policies && differences.resolvers ? 'Unchanged' : 'Evidence incomplete'}</span></div>
  {:else if before.inspection || inspection}
    <p class="muted">Run a lookup for the same destination and port in both observations to compare connection results.</p>
  {/if}

  {#if changes.length}
    <ul>{#each changes as change}<li>{change.label}</li>{/each}</ul>
  {:else}
    <p class="muted">No configuration differences found in comparable evidence.</p>
  {/if}

  {#if differences.routes === null}
    <p class="muted">Route comparison unavailable. One observation did not capture the routing table.</p>
  {:else if differences.routes.before.length || differences.routes.after.length}
    <details>
      <summary>Route differences ({differences.routes.before.length} before · {differences.routes.after.length} after)</summary>
      <div class="comparison-columns">
        <div><h3>Baseline</h3><RouteList routes={differences.routes.before} adapters={before.snapshot.adapters} /></div>
        <div><h3>Latest</h3><RouteList routes={differences.routes.after} adapters={after.adapters} /></div>
      </div>
    </details>
  {/if}
  {#if differences.policies === null || differences.resolvers === null}
    <p class="muted">Some DNS evidence was unavailable in one observation.</p>
  {/if}
  {#if differences.policies?.before.length || differences.policies?.after.length ||
       differences.resolvers?.before.length || differences.resolvers?.after.length}
    <details>
      <summary>DNS differences</summary>
      <div class="comparison-columns">
        {#each sides as side}
          {@const snapshot = side === 'before' ? before.snapshot : after}
          <div>
            <h3>{side === 'before' ? 'Baseline' : 'Latest'}</h3>
            {#each differences.policies?.[side] ?? [] as rule}
              <div class="fact"><div><strong>{rule.namespace}</strong><small>{rule.servers.join(', ') || 'No server listed'}</small></div></div>
            {/each}
            {#each differences.resolvers?.[side] ?? [] as resolver}
              <div class="fact"><div><strong>{interfaceLabel(snapshot, resolver.interfaceIndex)}</strong><small>{resolver.servers.join(', ')}</small></div></div>
            {/each}
          </div>
        {/each}
      </div>
    </details>
  {/if}
</div>

<style>
  .snapshot-label, .comparison-columns { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px; }
  .snapshot-label { padding-bottom: 8px; border-bottom: 1px solid var(--border); }
  .comparison-columns { margin-bottom: 7px; }
  h4 { margin: 4px 0; }
  @media (max-width: 600px) {
    .comparison-columns { grid-template-columns: 1fr; }
  }
</style>
