<script lang="ts">
  import type { Snapshot, Inspection } from './model';
  import { linkState, networkView } from './model';

  let { snapshot, inspection, selected, onselect }: {
    snapshot: Snapshot; inspection: Inspection | null; selected: string; onselect: (id: string) => void;
  } = $props();

  let { adapters, clients, otherAdapters, otherClients, selected: selectedRoutes } =
    $derived(networkView(snapshot, inspection));
  let rows = $derived(Math.max(2, clients.length, adapters.length));
  let mapHeight = $derived(Math.max(244, rows * 86 + 55));
  const py = (index: number) => 96 + index * 86;
  const edge = (x1: number, y1: number, x2: number, y2: number) =>
    'M ' + x1 + ' ' + y1 + ' H ' + ((x1 + x2) / 2) + ' V ' + y2 + ' H ' + x2;
  function systemEdge(y: number, to: number, dns = false) {
    const lane = dns ? mapHeight - 27 : 51;
    const entry = dns ? 488 : 461;
    return `M 178 ${y} H ${dns ? 222 : 205} V ${lane} H ${entry} V ${to} H 501`;
  }
</script>

<div class="diagram">
  <div class="map-scroll">
    <div class="map" style:height={mapHeight + 'px'}>
      <svg width="100%" height="100%" viewBox={'0 0 690 ' + mapHeight} preserveAspectRatio="none" aria-hidden="true">
        {#each adapters as adapter, i (adapter.index)}
          {#if !selectedRoutes.has(adapter.index) && snapshot.routes.some((route) => route.interfaceIndex === adapter.index)}
            <path d={systemEdge(py(0), py(i) - 13)} />
          {/if}
        {/each}
        {#each snapshot.resolvers.filter((r, i, all) => all.findIndex((a) => a.interfaceIndex === r.interfaceIndex) === i) as resolver (resolver.interfaceIndex)}
          {@const idx = adapters.findIndex((a) => a.index === resolver.interfaceIndex)}
          {#if idx >= 0}
            <path class="dns-line" d={systemEdge(py(1), py(idx) + 13, true)} />
          {/if}
        {/each}
        {#each clients as component, i (component.id)}
          {#each component.interfaces as idx (idx)}
            {@const j = adapters.findIndex((a) => a.index === idx)}
            {#if j >= 0}
              <path class="association" d={edge(442, py(i), 501, py(j))} />
            {/if}
          {/each}
        {/each}
        {#each adapters as adapter, i (adapter.index)}
          {#if selectedRoutes.has(adapter.index)}
            <path class="chosen" d={systemEdge(py(0), py(i) - 13)} />
          {/if}
        {/each}
      </svg>
      <div class="column system">
        <span class="column-label">WINDOWS</span>
        <button class:active={selected === 'routes'} onclick={() => onselect('routes')}>
          <span class="node-icon">↗</span><span><b>Routing</b><small>{snapshot.routes.length} route entries</small></span>
        </button>
        <button class:active={selected === 'dns'} onclick={() => onselect('dns')}>
          <span class="node-icon">◎</span><span><b>DNS</b><small>{snapshot.policies.length} Windows {snapshot.policies.length === 1 ? 'policy' : 'policies'}</small></span>
        </button>
      </div>
      <div class="column clients">
        <span class="column-label">NETWORK SOFTWARE</span>
        {#each clients as component (component.id)}
          <button class:active={selected === component.id} onclick={() => onselect(component.id)}>
            <span class="node-icon">{component.id === 'netbird' ? '◇' : '◈'}</span>
            <span><b>{component.name}</b><small><i class="green"></i>{component.mode ?? 'Connected'}</small></span>
          </button>
        {:else}
          <p class="empty-column">No connected VPN clients</p>
        {/each}
      </div>
      <div class="column interfaces">
        <span class="column-label">INTERFACES</span>
        {#each adapters as adapter (adapter.index)}
          <button title={adapter.name} class:active={selected === 'if-' + adapter.index} onclick={() => onselect('if-' + adapter.index)}>
            <span class="node-icon">{adapter.kind === 'Wi-Fi' ? '◉' : '⌁'}</span>
            <span><b>{adapter.name}</b><small>{selectedRoutes.has(adapter.index) ? 'Selected for destination' : adapter.kind}</small></span>
          </button>
        {:else}
          <p class="empty-column">No active interfaces reported</p>
        {/each}
      </div>
    </div>
  </div>
  <div class="legend">
    <span><i></i> Windows routes</span>
    <span><i class="dns"></i> Configured DNS</span>
    <span><i class="association-key"></i> Adapter association</span>
    {#if inspection}<span><i class="selected-key"></i> Route lookup</span>{/if}
  </div>
  {#if otherAdapters.length || otherClients.length}
    <details class="offline">
      <summary>Show more ({otherAdapters.length + otherClients.length})</summary>
      <div class="offline-list">
        {#each otherAdapters as adapter (adapter.index)}
          <button title={adapter.name} class:active={selected === 'if-' + adapter.index} onclick={() => onselect('if-' + adapter.index)}>
            <span><b>{adapter.name}</b><small>{linkState(adapter)}</small></span>
          </button>
        {/each}
        {#each otherClients as component (component.id)}
          <button class:active={selected === component.id} onclick={() => onselect(component.id)}>
            <span><b>{component.name}</b><small>{component.status === 'Unknown' ? 'Connection unconfirmed' : component.status}{component.service === 'Running' ? ' · Service running' : ''}</small></span>
          </button>
        {/each}
      </div>
    </details>
  {/if}
</div>

<style>
  .map-scroll { overflow: auto; }
  .map { min-width: 620px; position: relative; background-image: radial-gradient(var(--grid) 1px,transparent 1px); background-size: 16px 16px; }
  svg { position: absolute; inset: 0; pointer-events: none; }
  path { fill: none; stroke: var(--edge); stroke-width: 1.3; vector-effect: non-scaling-stroke; }
  .association { stroke-dasharray: 4 5; stroke: var(--muted); }
  .dns-line { stroke: var(--blue); stroke-dasharray: 2 5; }
  .chosen { stroke: var(--green); stroke-width: 2; }
  .column { position: absolute; top: 26px; display: grid; gap: 22px; width: 23%; }
  .system { left: 3%; }
  .clients { left: 40%; width: 24%; }
  .interfaces { left: 72.6%; width: 24%; }
  .column-label { color: var(--muted); font-size: 10px; letter-spacing: .09em; font-weight: 650; }
  button { height: 64px; background: var(--surface); border: 1px solid var(--border); border-radius: 8px; padding: 8px; text-align: left; display:flex; gap: 8px; align-items:center; min-width: 0; }
  button:hover { border-color: var(--muted); }
  button.active { border-color: var(--text); box-shadow: 0 0 0 1px var(--text); }
  button > span:last-child { min-width: 0; }
  b,small { display:block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  b { font-size: 12px; }
  small { color: var(--muted); font-size: 10px; margin-top: 4px; }
  .node-icon { flex: 0 0 28px; text-align:center; color: var(--text); background: var(--subtle); border-radius: 5px; padding:5px 0; }
  small i.green { display: inline-block; width: 5px; height: 5px; border-radius: 50%; background: var(--green); margin: 0 4px 2px 0; }
  .empty-column { color: var(--muted); font-size: 12px; margin: 13px 0; }
  .legend { display:flex; flex-wrap:wrap; gap: 10px 18px; border-top: 1px solid var(--border); padding: 12px 16px; color: var(--muted); font-size: 11px; }
  .legend span { display: flex; align-items: center; gap:6px; }
  .legend i { width: 15px; border-top: 2px solid var(--edge); }
  .legend i.dns { border-top: 2px dotted var(--blue); }
  .legend i.association-key { border-top: 2px dashed var(--muted); }
  .legend i.selected-key { border-color: var(--green); }
  .offline { border-top: 1px solid var(--border); padding: 11px 16px; }
  .offline summary { margin: 0; font-weight: 600; }
  .offline[open] summary { margin-bottom: 8px; }
  .offline-list { display: flex; flex-wrap: wrap; gap: 7px; max-height: 155px; overflow: auto; padding: 2px; }
  .offline button { height: auto; min-height: 41px; max-width: 100%; padding: 5px 9px; }
  @media (max-width: 650px) {
    .map { min-width: 0; height: auto !important; display: grid; gap: 16px; padding: 14px; }
    .map svg, .legend { display: none; }
    .column { position: static; width: auto; gap: 6px; }
    .column button { height: auto; min-height: 44px; }
  }
</style>
