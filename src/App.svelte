<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke, isTauri } from '@tauri-apps/api/core';
  import NetworkMap from './NetworkMap.svelte';
  import RouteList from './RouteList.svelte';
  import Comparison from './Comparison.svelte';
  import { changesBetween, demos, inspectionChanged, overlappingRoutes, policyMatches, reportName, sample } from './model';
  import type { Baseline, Change, Inspection, Report, Snapshot } from './model';
  import { downloadReport, importReport, parseReport, redact } from './reports';

  const desktop = isTauri();
  let snapshot = $state<Snapshot | null>(null);
  let inspection = $state<Inspection | null>(null);
  let changes = $state<Change[]>([]);
  let pinned = $state.raw<Baseline | null>(null);
  let replay = $state<Report | null>(desktop ? null : sample);
  let selected = $state(desktop ? 'routes' : 'netbird');
  let demoIndex = $state(0);
  let target = $state('');
  let expected = $state<number | null>(null);
  let watch = $state(false);
  let watchTcp = $state(false);
  let refreshing = $state(false);
  let inspecting = $state(false);
  let message = $state('');
  let fileInput: HTMLInputElement;
  let dialog: HTMLDialogElement;
  let dialogMode = $state<'export' | 'saved'>('export');
  let exportRedacted = $state(true);
  let saved = $state<{ id: number; savedAt: number }[]>([]);
  let epoch = 0;
  let targetRevision = 0;
  let lastWatch = 0;

  let currentSnapshot = $derived(replay?.snapshot ?? snapshot);
  let currentInspection = $derived(replay ? replay.inspection : inspection);
  let currentBaseline = $derived(replay ? replay.baseline : pinned);
  let visibleChanges = $derived(replay?.changes ?? changes);
  let expectedInterface = $derived(replay ? replay.expected : expected);
  let component = $derived(currentSnapshot?.components.find((item) => item.id === selected));
  let adapter = $derived(currentSnapshot?.adapters.find((a) => 'if-' + a.index === selected));
  let currentReport = $derived.by((): Report | null => {
    if (replay) return replay;
    if (!snapshot) return null;
    return { version: 1, snapshot, inspection, changes, expected, sample: false, redacted: false,
      ...(pinned && { baseline: pinned }) };
  });
  let reportPreview = $derived(currentReport && (exportRedacted ? redact(currentReport) : currentReport));
  let mismatches = $derived(currentInspection?.addresses.filter(
    (item) => item.selected && expectedInterface !== null && item.selected.interfaceIndex !== expectedInterface
  ) ?? []);
  let connectedClients = $derived(currentSnapshot?.components.filter((c) => c.status === 'Connected') ?? []);
  const clock = (value: number) => new Intl.DateTimeFormat(undefined, { timeStyle: 'medium' }).format(value);
  const date = (value: number) => new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(value);

  function fail(error: unknown) {
    message = error instanceof Error ? error.message : String(error);
  }

  async function refresh(forceInspection = false) {
    if (!desktop || replay || refreshing) return;
    refreshing = true;
    const run = epoch;
    try {
      const fresh = await invoke<Snapshot>('snapshot');
      if (run !== epoch) return;
      const observedChanges = snapshot ? changesBetween(snapshot, fresh) : [];
      changes = [...changes, ...observedChanges].slice(-100);
      snapshot = fresh;
      if (selected.startsWith('if-') && !fresh.adapters.some((a) => 'if-' + a.index === selected)) selected = 'routes';
      if (['netbird', 'warp'].includes(selected) && !fresh.components.some((c) => c.id === selected)) selected = 'routes';
      const watchDue = watch && Date.now() - lastWatch >= 30000;
      if (watchDue || (inspection && (forceInspection || observedChanges.length))) {
        await runInspection(watchDue && watchTcp, false);
      }
    } catch (error) {
      if (run === epoch) fail(error);
    } finally {
      refreshing = false;
    }
  }

  async function runInspection(tcp: boolean, manual = true) {
    if (!desktop || replay || inspecting || !target.trim()) return;
    inspecting = true;
    const run = epoch;
    const revision = targetRevision;
    const input = target;
    try {
      const result = await invoke<Inspection>('inspect_target', { target: input, tcp });
      if (run !== epoch || revision !== targetRevision) return;
      if (inspection && inspectionChanged(inspection, result)) {
        changes = [...changes, { time: result.time, label: 'Destination result changed' }].slice(-100);
      }
      inspection = result;
      if (manual || tcp || !watchTcp) lastWatch = Date.now();
      if (manual) {
        watchTcp = tcp;
        selected = 'target';
      }
    } catch (error) {
      if (run === epoch && revision === targetRevision) {
        fail(error);
        watch = false;
      }
    } finally {
      inspecting = false;
    }
  }

  onMount(() => {
    if (!desktop) return;
    void refresh();
    const timer = setInterval(() => void refresh(), 7000);
    return () => clearInterval(timer);
  });

  function openReplay(report: Report) {
    epoch++;
    watch = false;
    replay = report;
    selected = report.snapshot.components[0]?.id ?? (report.inspection ? 'target' : 'routes');
    dialog?.close();
  }

  function live() {
    epoch++;
    replay = null;
    selected = 'routes';
    void refresh();
  }

  function pinBaseline() {
    if (!snapshot || replay) return;
    pinned = { snapshot: $state.snapshot(snapshot), inspection: $state.snapshot(inspection) };
  }

  async function openFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    try { openReplay(await importReport(file)); } catch (error) { fail(error); }
  }

  async function openSaved() {
    dialogMode = 'saved';
    try {
      saved = await invoke('list_reports');
      if (!dialog.open) dialog.showModal();
    } catch (error) { fail(error); }
  }

  async function save() {
    if (!currentReport || replay) return;
    try {
      await invoke('save_report', { report: $state.snapshot(currentReport) });
      message = 'Snapshot saved on this computer.';
    } catch (error) { fail(error); }
  }

  async function readSaved(id: number) {
    try { openReplay(parseReport(await invoke('read_report', { id }))); }
    catch (error) { fail(error); }
  }

  async function removeSaved(id: number) {
    try {
      await invoke('delete_report', { id });
      saved = saved.filter((item) => item.id !== id);
    } catch (error) { fail(error); }
  }

  function openExport() {
    dialogMode = 'export';
    exportRedacted = true;
    dialog.showModal();
  }

  async function copySummary() {
    if (!reportPreview) return;
    const report = reportPreview;
    const summary = [
      '# RouteDoctor report',
      '',
      'Context: ' + reportName(report),
      'Components: ' + (report.snapshot.components.map((c) => c.name + ' (' + c.service + ', ' + c.status + ')').join(', ') || 'None detected'),
      ...(report.inspection?.addresses.map((a) =>
        '- IPv' + a.family + ' ' + a.address + ': ' + (a.selected ?
          a.selected.prefix + ' via interface ' + a.selected.interfaceIndex : 'route unavailable') +
        (a.tcp ? ' · TCP ' + a.tcp : '')
      ) ?? []),
      ...(report.inspection?.dnsError ? [report.inspection.dnsError] : []),
      ...(report.baseline ? ['A before/after comparison is included in the JSON report.'] : []),
      'Route selections describe Windows configuration at the time of lookup.',
    ].join('\n');
    try {
      await navigator.clipboard.writeText(summary);
      dialog.close();
      message = 'Summary copied.';
    } catch (error) { fail(error); }
  }
</script>

<svelte:head><meta name="description" content="RouteDoctor Windows network explorer and local incident viewer." /></svelte:head>

<header class="topbar">
  <div class="top-inner">
    <div class="brand"><span class="mark">⤴</span> RouteDoctor <span class="divider">/</span><span class="muted product-label">Explorer</span></div>
    <nav aria-label="Workspace">
      {#if desktop}<button class="quiet" class:pressed={!replay} onclick={live}>Live</button>{/if}
      <button class="quiet" class:pressed={!!replay?.sample} onclick={() => { demoIndex = 0; openReplay(sample); }}>Sample setup</button>
      {#if desktop}<button class="quiet" onclick={openSaved}>Saved</button>{/if}
      <button class="control" onclick={() => fileInput.click()}>Open report</button>
      <input hidden type="file" accept=".json,application/json" bind:this={fileInput} onchange={openFile} />
    </nav>
  </div>
</header>

<main>
  <section class="intro">
    <div><div class="eyebrow"><span class="indicator" class:live-dot={!replay && !!snapshot}></span>{replay ? (replay.sample ? 'SAMPLE DATA' : 'SAVED REPORT') : 'LOCAL WINDOWS SESSION'}</div>
      <h1>Network explorer</h1>
      <p>See which services, routes, and DNS settings are active on this PC.</p>
    </div>
    <div class="actions">
      {#if desktop && !replay}<button class="control" disabled={refreshing} onclick={() => refresh(true)}>{refreshing ? 'Refreshing…' : '↻ Refresh'}</button>{/if}
      {#if currentReport}
        {#if desktop && !replay}<button class="control" onclick={save}>Save snapshot</button>{/if}
        <button class="control primary" onclick={openExport}>Export report</button>
      {/if}
    </div>
  </section>

  {#if desktop && !replay}
    <form class="target-bar panel" onsubmit={(event) => { event.preventDefault(); void runInspection(false); }}>
      <label>
        <span class="sr-only">Destination</span>
        <input placeholder="Enter a hostname, IP address, or URL" bind:value={target}
          oninput={() => { targetRevision++; watch = false; inspection = null; }} />
      </label>
      <label class="sr-only" for="expected">Expected interface</label>
      <select id="expected" bind:value={expected}>
        <option value={null}>Any interface</option>
        {#each currentSnapshot?.adapters ?? [] as candidate (candidate.index)}
          <option value={candidate.index}>Expect {candidate.name}</option>
        {/each}
      </select>
      <button class="control primary" disabled={!target.trim() || inspecting} type="submit">{inspecting ? 'Checking…' : 'Inspect'}</button>
      <button class="control" disabled={!target.trim() || inspecting} type="button" onclick={() => runInspection(true)}>Test TCP</button>
    </form>
    {#if inspection}
      <label class="watch"><input type="checkbox" bind:checked={watch} onchange={() => { lastWatch = Date.now(); }} />
        Recheck this destination every 30 seconds while open</label>
    {/if}
  {:else if replay}
    <div class="replay-bar panel">
      <span class="replay-icon">◫</span>
      <div><b>{reportName(replay)}</b><small>{replay.sample ? 'Explore a simulated NetBird and WARP incident.' : replay.redacted ? 'Redacted report · Times are relative to the saved snapshot.' : 'Recorded network evidence · No live probes'}</small></div>
      {#if replay.sample && !replay.redacted}
        <label class="sr-only" for="demo-case">Sample incident</label>
        <select id="demo-case" class="control" bind:value={demoIndex} onchange={() => openReplay(demos[demoIndex].report)}>
          {#each demos as demo, index}<option value={index}>{demo.title}</option>{/each}
        </select>
      {/if}
      {#if currentInspection}<button class="control" onclick={() => selected = 'target'}>Inspect destination</button>{/if}
    </div>
  {/if}

  {#if currentSnapshot}
    <section class="workspace">
      <div class="left-stack">
        <section class="panel">
          <div class="panel-head">
            <div><h2>Connected network</h2><p>{connectedClients.length} connected VPN {connectedClients.length === 1 ? 'client' : 'clients'} · {currentSnapshot.adapters.filter((a) => a.up && a.kind !== 'Loopback').length} interfaces up</p></div>
            <span class="timestamp mono">{replay?.redacted ? 'REDACTED' : clock(currentSnapshot.time)}</span>
          </div>
          <NetworkMap snapshot={currentSnapshot} inspection={currentInspection} {selected} onselect={(id) => selected = id} />
        </section>
        {#if currentBaseline || !replay}
          <section class="panel">
            <div class="panel-head">
              <div><h2>Before and after</h2>
                <p>{currentBaseline ? 'Compare the pinned observation with the latest one' : 'Pin a snapshot before changing a VPN or network setting.'}</p>
              </div>
              {#if !replay}
                {#if pinned}<button class="quiet" onclick={() => pinned = null}>Clear baseline</button>{/if}
                <button class="control" onclick={pinBaseline}>{pinned ? 'Replace baseline' : 'Pin baseline'}</button>
              {/if}
            </div>
            {#if currentBaseline}
              <Comparison before={currentBaseline} after={currentSnapshot} inspection={currentInspection} redacted={replay?.redacted ?? false} />
            {/if}
          </section>
        {/if}
        <section class="panel timeline">
          <div class="panel-head"><div><h2>Session changes</h2><p>{replay ? 'Recorded observations' : 'Changes detected while RouteDoctor is open'}</p></div></div>
          {#each [...visibleChanges].reverse() as change}
            <div class="event"><time class="mono">{clock(change.time)}</time><span>{change.label}</span></div>
          {:else}
            <p class="empty muted">No changes observed yet.</p>
          {/each}
        </section>
      </div>

      <aside class="panel inspector" aria-label="Evidence inspector">
        <div class="panel-head">
          <div><div class="eyebrow">INSPECTOR</div>
            <h2>{component?.name ?? adapter?.name ?? (selected === 'dns' ? 'Windows DNS' : selected === 'target' && currentInspection ? 'Destination' : 'Windows routing')}</h2>
          </div>
          <span class="badge">{component?.status ?? (selected === 'target' ? 'Lookup' : 'Windows')}</span>
        </div>
        <div class="inspector-body">
          {#if component}
            <div class="fact"><span>Background service</span><strong>{component.service}</strong></div>
            <div class="fact"><span>Client connection</span><strong>{component.status}</strong></div>
            {#if component.mode}<div class="fact"><span>Client mode</span><strong>{component.mode}</strong></div>{/if}
            {#if component.peerSummary}<div class="fact"><span>NetBird peers</span><strong>{component.peerSummary}</strong></div>{/if}
            {#if component.networks.length}<h3>Client-reported networks</h3>
              {#each component.networks as network}<span class="token mono">{network}</span>{/each}
            {/if}
            {#if component.splitTunnel || component.fallbackDomains?.length || component.dnsGroups?.length}
              <details>
                <summary>Client routing and DNS policies</summary>
                <p class="muted">Reported by the client. Check the Windows route lookup for the selected destination.</p>
                {#if component.splitTunnel}
                  <h3>Split tunnel · {component.splitTunnel.mode === 'include' ? 'Include' : 'Exclude'}</h3>
                  {#if component.mode === 'DNS only' || component.mode === 'Posture only'}
                    <p class="muted">The reported client mode does not tunnel this PC’s general IP traffic.</p>
                  {/if}
                  {#each component.splitTunnel.entries as entry}
                    <span class="token mono">{entry}</span>
                  {:else}<p class="muted">No entries reported.</p>{/each}
                {/if}
                {#if component.fallbackDomains?.length}
                  <h3>DNS fallback domains</h3>
                  {#each component.fallbackDomains as domain}<span class="token mono">{domain}</span>{/each}
                {/if}
                {#if component.dnsGroups?.length}
                  <h3>NetBird DNS groups</h3>
                  {#each component.dnsGroups as group}
                    <div class="fact">
                      <div><strong>{group.domains.map((domain) => domain === '.' ? 'Default namespace' : domain).join(', ') || 'Namespace not reported'}</strong>
                        <small>{group.servers.join(', ')}</small></div>
                      <span>{group.enabled ? 'Enabled' : 'Disabled'}</span>
                    </div>
                  {/each}
                {/if}
              </details>
            {/if}
            {#each currentSnapshot.adapters.filter((item) => component?.interfaces.includes(item.index) && item.addresses?.length) as related (related.index)}
              <h3>Windows IP addresses · {related.name}</h3>
              {#each related.addresses ?? [] as address}<span class="token mono">{address}</span>{/each}
            {/each}
            <h3>Associated Windows routes</h3>
            <p class="muted">{component.adapterAddressMatch
              ? 'The address reported by NetBird matches a unique active Windows adapter.'
              : 'Association is inferred from adapter names. Route entries show configured paths.'}</p>
            {#if component.status === 'Disconnected' && currentSnapshot.routes.some((r) => component?.interfaces.includes(r.interfaceIndex) && r.nextHop)}
              <div class="notice"><b>Routes remain while the client reports disconnected</b><p>Check whether Windows selects one of these routes for the affected destination.</p></div>
            {/if}
            <RouteList routes={currentSnapshot.routes.filter((r) => component?.interfaces.includes(r.interfaceIndex))} adapters={currentSnapshot.adapters} />
            {@const configuredResolvers = currentSnapshot.resolvers.filter((r) => component?.interfaces.includes(r.interfaceIndex))}
            {#if configuredResolvers.length}
              <h3>DNS on associated adapters</h3>
              {#each configuredResolvers as resolver}
                <div class="fact mono">{resolver.servers.join(', ')}</div>
              {/each}
            {/if}
            {#if component.sources.length}
              <h3>Evidence</h3><ul>{#each component.sources as source}<li>{source}</li>{/each}</ul>
            {/if}
          {:else if adapter}
            <div class="fact"><span>Interface type</span><strong>{adapter.kind}</strong></div>
            <div class="fact"><span>Link state</span><strong>{adapter.up ? 'Up' : 'Down'}</strong></div>
            <p class="muted">{adapter.description}</p>
            <h3>Windows IP addresses</h3>
            {#each adapter.addresses ?? [] as address}<span class="token mono">{address}</span>
            {:else}<p class="muted">{adapter.addresses ? 'No assigned IP addresses.' : 'Address evidence unavailable.'}</p>{/each}
            <h3>Configured routes</h3>
            <RouteList routes={currentSnapshot.routes.filter((r) => r.interfaceIndex === adapter?.index)} adapters={currentSnapshot.adapters} />
          {:else if selected === 'dns'}
            <p class="muted">These are configured Windows settings. A specific application may use its own resolver.</p>
            <h3>Effective name resolution policies</h3>
            {#each currentSnapshot.policies as policy}
              <div class="fact"><div><strong>{policy.namespace}</strong><small>{policy.servers.join(', ') || 'No server listed'}</small></div></div>
            {:else}<p class="muted">No policy entries reported.</p>{/each}
            <h3>Adapter DNS servers</h3>
            {#each currentSnapshot.resolvers as resolver}
              <div class="fact"><div><strong>{currentSnapshot.adapters.find((a) => a.index === resolver.interfaceIndex)?.name ?? 'Interface ' + resolver.interfaceIndex}</strong><small>{resolver.servers.join(', ')}</small></div></div>
            {:else}<p class="muted">No adapter DNS servers reported.</p>{/each}
          {:else if selected === 'target' && currentInspection}
            <p class="destination mono">{currentInspection.host}{currentInspection.port === null ? '' : ' · ' + currentInspection.port}</p>
            {#if !replay}<p class="muted">Last route lookup at {clock(currentInspection.time)}.</p>{/if}
            {#if currentInspection.dnsError}<div class="notice">{currentInspection.dnsError}</div>{/if}
            {#if mismatches.length}
              <div class="notice"><b>Windows selected a different interface</b><p>Check overlapping routes and the intended VPN’s route configuration.</p></div>
            {/if}
            {#each currentInspection.addresses as result}
              <section class="result">
                <div class="result-top"><span class="mono">IPv{result.family} · {result.address}</span>{#if result.tcp}<span class="badge">{result.tcp}</span>{/if}</div>
                <p>{result.decision}</p>
                {#if result.source}<p class="muted mono">Source {result.source}</p>{/if}
                {#if result.selected}<RouteList routes={[result.selected]} adapters={currentSnapshot.adapters} />{/if}
                {#if result.lookupError}<p class="muted">{result.lookupError}</p>{/if}
                {#if overlappingRoutes(result).length}
                  <p class="muted">Other interfaces have routes covering this address. Check whether the selected interface reaches the network you intended.</p>
                {/if}
                {#if result.alternatives.length}<details><summary>Other matching routes ({result.alternatives.length})</summary><RouteList routes={result.alternatives} adapters={currentSnapshot.adapters} /></details>{/if}
              </section>
            {/each}
            {#if currentInspection.truncated}<p class="muted">Showing up to four addresses per family.</p>{/if}
            {#if !replay?.redacted}
              {#each currentSnapshot.policies.filter((p) => policyMatches(currentInspection?.host ?? '', p.namespace)) as policy}
                <div class="fact"><div><strong>Configured DNS policy</strong><small>{policy.namespace} · {policy.servers.join(', ') || 'No server listed'}</small></div></div>
              {/each}
            {/if}
            <p class="muted">Windows chooses a route for each address. A more-specific VPN route can take precedence even when the default route stays the same.</p>
            <p class="muted">A TCP timeout alone does not identify the blocking device or software.</p>
          {:else}
            <p class="muted">Enter a destination to see Windows’ selected route and compare it with other matching routes.</p>
            {#if currentInspection}<button class="control" onclick={() => selected = 'target'}>Show destination lookup</button>{/if}
            <h3>Default routes</h3>
            <p class="muted">A destination lookup checks whether a more-specific route takes precedence.</p>
            <RouteList routes={currentSnapshot.routes.filter((r) => r.prefix.endsWith('/0'))} adapters={currentSnapshot.adapters} />
            <details><summary>All Windows routes</summary><RouteList routes={currentSnapshot.routes} adapters={currentSnapshot.adapters} /></details>
          {/if}
          {#if currentSnapshot.issues.length}
            <details><summary>Unavailable evidence ({currentSnapshot.issues.length})</summary>
              <ul>{#each currentSnapshot.issues as issue}<li>{issue}</li>{/each}</ul>
            </details>
          {/if}
        </div>
      </aside>
    </section>
  {:else}
    <div class="panel loading">{refreshing ? 'Reading Windows network configuration…' : 'Waiting for Windows observations.'}</div>
  {/if}
  <footer><span>RouteDoctor Explorer Preview</span><span>Local reports · Read-only diagnostics</span></footer>
</main>

{#if message}
  <div class="toast" role="status"><span>{message}</span><button class="quiet" aria-label="Dismiss notice" onclick={() => message = ''}>×</button></div>
{/if}

<dialog bind:this={dialog} aria-labelledby="dialog-title">
  <div class="panel-head"><h2 id="dialog-title">{dialogMode === 'saved' ? 'Saved reports' : 'Export report'}</h2><button class="quiet" aria-label="Close" onclick={() => dialog.close()}>×</button></div>
  <div class="modal-body">
    {#if dialogMode === 'saved'}
      {#each saved as item (item.id)}
        <div class="fact"><button class="quiet" onclick={() => readSaved(item.id)}>{date(item.savedAt)}</button><button class="quiet" onclick={() => removeSaved(item.id)}>Delete</button></div>
      {:else}<p class="muted">No snapshots saved on this computer.</p>{/each}
    {:else if reportPreview}
      <label class="watch"><input type="checkbox" bind:checked={exportRedacted} /> Redact addresses, names, exact times, and raw descriptions</label>
      <p class="muted">{reportPreview.snapshot.components.length} components · {reportPreview.snapshot.routes.length} routes · {reportPreview.changes.length} session changes</p>
      <pre class="export-content">{JSON.stringify(reportPreview, null, 2)}</pre>
      <div class="actions"><button class="control" onclick={copySummary}>Copy summary</button>
        <button class="control primary" onclick={() => {
          try { if (reportPreview) downloadReport($state.snapshot(reportPreview)); dialog.close(); } catch (error) { fail(error); }
        }}>Download JSON</button>
      </div>
    {/if}
  </div>
</dialog>
