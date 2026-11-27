<script lang="ts">
  import { metric } from './model';
  import type { Route, Adapter } from './model';
  let { routes, adapters }: { routes: Route[]; adapters: Adapter[] } = $props();
  let showAll = $state(false);
</script>

{#if routes.length === 0}
  <p class="muted">No route entries to show.</p>
{:else}
  <div class="route-table">
    {#each (showAll ? routes : routes.slice(0, 8)) as route}
      <div class="fact">
        <div><strong class="mono">{route.prefix}</strong><small>{adapters.find((a) => a.index === route.interfaceIndex)?.name ?? 'Interface ' + route.interfaceIndex} · {route.nextHop ?? 'On-link'}</small></div>
        <span title="Route and interface metric">{metric(route)}</span>
      </div>
    {/each}
  </div>
  {#if routes.length > 8}
    <button class="quiet" onclick={() => showAll = !showAll}>{showAll ? 'Show fewer routes' : 'Show all ' + routes.length + ' routes'}</button>
  {/if}
{/if}
