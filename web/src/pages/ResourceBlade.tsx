import { Fragment, Suspense, useEffect, useState } from 'react'
import { Link, useNavigate, useParams, useSearch } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Badge, Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, DialogTrigger, Field, Input,
  MessageBar, MessageBarBody, Spinner, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, tokens, Checkbox,
} from '@fluentui/react-components'
import { ChevronsLeft, ChevronsRight, Copy, ExternalLink, Eye, EyeOff, Play, RefreshCw, Repeat, Square, Trash2 } from 'lucide-react'
import { apis, parseId, Resource } from '../api'
import { notify, useProgress } from '../events'
import { Card, Loading, StatusBadge, friendlyType } from '../ui'
import { providerBlades } from '../blades/registry'
import { addResource } from '../recents'
import { ServiceIcon } from '../icons'
import { MenuIcon } from '../menuIcons'
import { TagsEditor } from './TagsEditor'

export function ResourceBlade() {
  const { rg, ns, rtype, name } = useParams({ from: '/resource/$rg/$ns/$rtype/$name' })
  const { blade } = useSearch({ from: '/resource/$rg/$ns/$rtype/$name' })
  const id = `/subscriptions/${'00000000-0000-0000-0000-000000000001'}/resourceGroups/${rg}/providers/${ns}/${rtype}/${name}`
  const nav = useNavigate()
  const [sideOpen, setSideOpen] = useState(() => localStorage.getItem('blade-nav-open') !== '0')
  const qc = useQueryClient()
  const q = useQuery({
    queryKey: ['resource', id.toLowerCase()], queryFn: () => apis.resource(id),
    refetchInterval: d => (['Creating', 'Deleting'].includes(d.state.data?.properties.provisioningState ?? '') ? 2000 : false),
    retry: false,
  })
  useEffect(() => { if (q.data) addResource({ id: q.data.id, name: q.data.name, type: q.data.type }) }, [q.data?.id]) // eslint-disable-line react-hooks/exhaustive-deps
  const [confirm, setConfirm] = useState(false)
  const [deleteData, setDeleteData] = useState(true)
  const act = useMutation({
    mutationFn: (a: 'start' | 'stop' | 'restart') => apis.action(id, a),
    onSuccess: (_, a) => { notify('success', `${a} succeeded: ${name}`); qc.invalidateQueries({ queryKey: ['resource', id.toLowerCase()] }); qc.invalidateQueries({ queryKey: ['resources'] }) },
    onError: (e: Error, a) => notify('error', `${a} failed: ${name}`, e.message),
  })
  const del = useMutation({
    mutationFn: () => apis.deleteResource(`${id}?deleteData=${deleteData}`),
    onSuccess: () => { notify('success', `Deleted ${name}`); qc.invalidateQueries({ queryKey: ['resources'] }); nav({ to: '/resources', search: { q: '' } }) },
    onError: (e: Error) => notify('error', `Delete failed: ${name}`, e.message),
  })

  if (q.isLoading) return <Loading />
  if (q.error || !q.data) return <div style={{ padding: 24 }}><MessageBar intent="error"><MessageBarBody>{(q.error as Error)?.message ?? 'Not found'}</MessageBarBody></MessageBar></div>
  const r = q.data
  const state = r.properties.provisioningState
  const busy = state === 'Creating' || state === 'Deleting'
  const extra = (providerBlades[r.type.toLowerCase()] ?? []).filter(b => !b.when || b.when(r))
  const tabs = [
    { key: 'overview', title: 'Overview' },
    { key: 'connection', title: 'Connection' },
    ...extra.map(b => ({ key: b.key, title: b.title })),
    { key: 'activity', title: 'Activity log' },
    { key: 'logs', title: 'Logs' },
  ]
  // Container registries follow the real portal's menu order
  const ORDER: Record<string, string[]> = { 'microsoft.containerregistry/registries': ['overview', 'activity', 'iam', 'quickstart', 'repos', 'connection', 'logs'] }
  const order = ORDER[r.type.toLowerCase()]
  if (order) tabs.sort((a, b) => order.indexOf(a.key) - order.indexOf(b.key))
  const active = tabs.find(t => t.key === blade) ?? tabs[0]
  const ExtraBlade = extra.find(b => b.key === active.key)?.component

  return (
    <div style={{ display: 'flex', height: '100%' }}>
      <aside style={{ width: sideOpen ? 200 : 44, overflow: 'hidden', flexShrink: 0, borderRight: `1px solid ${tokens.colorNeutralStroke2}`, background: tokens.colorNeutralBackground1, padding: '12px 0' }}>
        <Button appearance="subtle" size="small" aria-label={sideOpen ? 'Collapse menu' : 'Expand menu'} title={sideOpen ? 'Collapse menu' : 'Expand menu'}
          icon={sideOpen ? <ChevronsLeft /> : <ChevronsRight />} style={{ marginLeft: 6 }}
          onClick={() => setSideOpen(o => { localStorage.setItem('blade-nav-open', o ? '0' : '1'); return !o })} />
        {sideOpen && <div style={{ padding: '0 16px 12px' }}>
          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}><ServiceIcon type={r.type} kind={(r.properties.kind as string) ?? 'functionapp'} size={28} /><Text weight="semibold">{r.name}</Text></div>
          <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>{friendlyType(r.type)}</Text>
        </div>}
        {tabs.map(t => (
          <Link key={t.key} to="/resource/$rg/$ns/$rtype/$name" params={{ rg, ns, rtype, name }} search={{ blade: t.key }}
            title={t.title} aria-label={t.title} style={{ display: 'flex', alignItems: 'center', gap: 10, padding: sideOpen ? '8px 16px' : '8px 14px', textDecoration: 'none', color: 'inherit', fontWeight: t.key === active.key ? 600 : 400,
              background: t.key === active.key ? tokens.colorNeutralBackground1Selected : undefined }}>
            <MenuIcon k={t.key} />{sideOpen && t.title}
          </Link>
        ))}
      </aside>
      <section style={{ flex: 1, minWidth: 0, overflow: 'auto' }}>
        <div style={{ padding: '8px 16px 0', background: tokens.colorNeutralBackground1, fontSize: 12 }}>
          <Link to="/groups">Resource groups</Link> › <Link to="/group/$rg" params={{ rg }}>{rg}</Link> › <b>{r.name}</b>
        </div>
        <div style={{ display: 'flex', gap: 8, padding: '8px 16px', background: tokens.colorNeutralBackground1, borderBottom: `1px solid ${tokens.colorNeutralStroke2}`, flexWrap: 'wrap' }}>
          <Button appearance="subtle" icon={<Play />} disabled={busy || act.isPending || r.properties.powerState === 'Running'} onClick={() => act.mutate('start')}>Start</Button>
          <Button appearance="subtle" icon={<Square />} disabled={busy || act.isPending || r.properties.powerState !== 'Running'} onClick={() => act.mutate('stop')}>Stop</Button>
          <Button appearance="subtle" icon={<Repeat />} disabled={busy || act.isPending} onClick={() => act.mutate('restart')}>Restart</Button>
          <Button appearance="subtle" icon={<RefreshCw />} onClick={() => q.refetch()}>Refresh</Button>
          <Button appearance="subtle" icon={<Trash2 />} disabled={state === 'Deleting'} onClick={() => setConfirm(true)}>Delete</Button>
          {act.isPending && <Spinner size="tiny" />}
        </div>
        <div style={{ padding: 24, display: 'grid', gap: 16 }}>
          {state === 'Failed' && <MessageBar intent="error"><MessageBarBody>Provisioning failed: {r.properties.error}</MessageBarBody></MessageBar>}
          {active.key === 'overview' && <Overview r={r} />}
          {active.key === 'connection' && <ConnectionBlade r={r} disabled={busy || state === 'Failed'} />}
          {active.key === 'logs' && <LogsBlade r={r} disabled={busy} />}
          {active.key === 'activity' && <ResourceActivity r={r} />}
          {ExtraBlade && <Suspense fallback={<Loading />}><ExtraBlade resource={r} /></Suspense>}
        </div>
      </section>
      <Dialog open={confirm} onOpenChange={(_, d) => setConfirm(d.open)}>
        <DialogSurface><DialogBody>
          <DialogTitle>Delete {r.name}?</DialogTitle>
          <DialogContent>
            <Text block>The container(s) for this resource will be removed.</Text>
            <Checkbox checked={deleteData} onChange={(_, d) => setDeleteData(!!d.checked)} label="Also delete stored data (volumes)" />
          </DialogContent>
          <DialogActions>
            <DialogTrigger disableButtonEnhancement><Button>Cancel</Button></DialogTrigger>
            <Button appearance="primary" disabled={del.isPending} onClick={() => del.mutate()}>{del.isPending ? 'Deleting…' : 'Delete'}</Button>
          </DialogActions>
        </DialogBody></DialogSurface>
      </Dialog>
    </div>
  )
}

/** Copyable value (URL, host name, id) shown in Essentials / Endpoints. */
function CopyValue({ value, label }: { value: string; label: string }) {
  return (
    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, minWidth: 0, maxWidth: '100%' }}>
      <span style={{ fontFamily: 'ui-monospace, Consolas, monospace', overflowWrap: 'anywhere' }}>{value}</span>
      <Button size="small" appearance="subtle" aria-label={`Copy ${label}`} title="Copy to clipboard" icon={<Copy />}
        onClick={() => { navigator.clipboard?.writeText(value); notify('info', 'Copied', label) }} />
    </span>
  )
}
const isCopyable = (k: string, v: string) => !/^note$/i.test(k) && v.length > 0
const link = (v: string) => /^https?:\/\//.test(v)

function Overview({ r }: { r: Resource }) {
  const p = parseId(r.id)
  const progress = useProgress(r.id)
  const ready = r.properties.provisioningState === 'Succeeded'
  const conn = useQuery({ queryKey: ['connection', r.id.toLowerCase()], queryFn: () => apis.connection(r.id), enabled: ready, retry: false })
  const catalog = useQuery({ queryKey: ['catalog'], queryFn: apis.catalog })
  const item = catalog.data?.find(c => c.resource_type.toLowerCase() === r.type.toLowerCase())
  const pr = r.properties
  const qc = useQueryClient()
  const saveTags = useMutation({
    mutationFn: (tags: Record<string, string>) => apis.putResource(p.rg, r.type, r.name, { tags }),
    onSuccess: () => { notify('success', 'Tags saved'); qc.invalidateQueries({ queryKey: ['resource', r.id.toLowerCase()] }); qc.invalidateQueries({ queryKey: ['resources'] }) },
    onError: (e: Error) => notify('error', 'Could not save tags', e.message),
  })
  const isRegistry = r.type.toLowerCase() === 'microsoft.containerregistry/registries'
  const essentials: [string, React.ReactNode][] = [
    ...(isRegistry ? [
      ['Login server', <CopyValue key="ls" value={String(pr.loginServer ?? '')} label="Login server" />] as [string, React.ReactNode],
      ['Creation date', pr.creationDate ? new Date(String(pr.creationDate)).toLocaleString() : '—'] as [string, React.ReactNode],
      ['Pricing plan', String(pr.sku?.name ?? 'Basic')] as [string, React.ReactNode],
      ['Provisioning state', String(pr.provisioningState ?? '')] as [string, React.ReactNode],
      ['Soft delete (Preview)', 'Disabled'] as [string, React.ReactNode],
      ['Domain name label scope', 'Unsecure'] as [string, React.ReactNode],
    ] : []),
    ['Resource group', <Link key="rg" to="/group/$rg" params={{ rg: p.rg }}>{p.rg}</Link>],
    ['Status', <StatusBadge key="s" r={r} />],
    ['Location', r.location],
    ['Subscription', 'Local subscription'],
    ['Subscription ID', <CopyValue key="sid" value={r.id.split('/')[2]} label="Subscription ID" />],
    ['Resource ID', <CopyValue key="rid" value={r.id} label="Resource ID" />],
    ...(pr.version ? [['Version', String(pr.version)] as [string, string]] : []),
    ...(pr.protocol ? [['Protocol', String(pr.protocol).toUpperCase()] as [string, string]] : []),
    ['Tags', <TagsEditor key="tags" tags={r.tags} saving={saveTags.isPending} onSave={t => saveTags.mutate(t)} />],
  ]
  const endpoints = Object.entries(conn.data?.endpoints ?? {}).filter(([k, v]) => isCopyable(k, v))
  const ports = Object.entries((pr.ports ?? {}) as Record<string, number>)
  return (
    <>
      {pr.provisioningState === 'Creating' && (
        <MessageBar intent="info"><MessageBarBody><Spinner size="tiny" style={{ display: 'inline-flex', marginRight: 8 }} />Deployment in progress… {progress}</MessageBarBody></MessageBar>
      )}
      {pr.autoStopped && pr.powerState === 'Stopped' && (
        <MessageBar intent="info"><MessageBarBody>Stopped automatically after being idle to save memory. Your data is kept; it starts again when you use it in the portal, or press Start.</MessageBarBody></MessageBar>
      )}
      <Card>
        <Text weight="semibold" size={400} block style={{ marginBottom: 8 }}>Essentials</Text>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(320px, 1fr))', columnGap: 48, rowGap: 14 }}>
          {essentials.map(([k, v]) => <div key={k} style={{ minWidth: 0 }}><Text block style={{ color: tokens.colorNeutralForeground3 }}>{k}</Text><div style={{ minWidth: 0 }}>{v}</div></div>)}
        </div>
      </Card>
      {endpoints.length > 0 && (
        <Card>
          <Text weight="semibold" size={400} block style={{ marginBottom: 8 }}>Endpoints</Text>
          <div style={{ display: 'grid', gridTemplateColumns: '180px 1fr', rowGap: 6 }}>
            {endpoints.map(([k, v]) => (
              <Fragment key={k}>
                <Text style={{ color: tokens.colorNeutralForeground3, textTransform: 'capitalize' }}>{k}</Text>
                <div style={{ minWidth: 0, display: 'flex', alignItems: 'center', gap: 6 }}>
                  <CopyValue value={v} label={k} />
                  {link(v) && <a href={v} target="_blank" rel="noreferrer" title="Open"><ExternalLink /></a>}
                </div>
              </Fragment>
            ))}
          </div>
          <Text size={200} block style={{ color: tokens.colorNeutralForeground3, marginTop: 8 }}>Keys and connection strings are on the Connection tab.</Text>
        </Card>
      )}
      <Card>
        <Text weight="semibold" size={400} block style={{ marginBottom: 8 }}>Runtime</Text>
        <div style={{ display: 'grid', gridTemplateColumns: '180px 1fr', rowGap: 6 }}>
          <Text style={{ color: tokens.colorNeutralForeground3 }}>Power state</Text><div>{pr.powerState ?? '—'}</div>
          {item && <><Text style={{ color: tokens.colorNeutralForeground3 }}>Memory (estimated)</Text><div>about {item.est_ram_mb} MB while running; 0 when stopped</div></>}
          {ports.map(([k, v]) => <Fragment key={k}><Text style={{ color: tokens.colorNeutralForeground3 }}>Port: {k}</Text><div><CopyValue value={String(v)} label={`${k} port`} /></div></Fragment>)}
        </div>
      </Card>
      <details>
        <summary style={{ cursor: 'pointer' }}><Text weight="semibold">JSON view</Text></summary>
        <Card><pre style={{ margin: 0, fontSize: 12, overflow: 'auto' }}>{JSON.stringify(r, null, 2)}</pre></Card>
      </details>
    </>
  )
}

function CopyRow({ label, value, secret, extra }: { label: string; value: string; secret?: boolean; extra?: React.ReactNode }) {
  const [show, setShow] = useState(!secret)
  return (
    <Field label={label}>
      <div style={{ display: 'flex', gap: 4 }}>
        <Input readOnly value={value} type={show ? 'text' : 'password'} style={{ flex: 1, fontFamily: 'monospace' }} />
        {secret && <Button aria-label={show ? 'Hide' : 'Show'} icon={show ? <EyeOff /> : <Eye />} onClick={() => setShow(s => !s)} />}
        <Button aria-label={`Copy ${label}`} icon={<Copy />} onClick={() => { navigator.clipboard?.writeText(value); notify('info', 'Copied', label) }} />
        {extra}
      </div>
    </Field>
  )
}

export function ConnectionBlade({ r, disabled }: { r: Resource; disabled: boolean }) {
  const qc = useQueryClient()
  const { data, error, isLoading } = useQuery({ queryKey: ['connection', r.id.toLowerCase()], queryFn: () => apis.connection(r.id), enabled: !disabled })
  const regen = useMutation({
    mutationFn: (k: string) => apis.regenerateKey(r.id, k),
    onSuccess: (c, k) => { qc.setQueryData(['connection', r.id.toLowerCase()], c); qc.invalidateQueries({ queryKey: ['resource', r.id.toLowerCase()] }); notify('success', `${k} regenerated`, 'The resource restarted to apply the new key. Anything using the old key must be updated.') },
    onError: (e: Error, k) => notify('error', `Could not regenerate ${k}`, e.message),
  })
  const canRegenerate = r.type.toLowerCase() === 'microsoft.storage/storageaccounts'
  if (disabled) return <Text>Connection details are available once the resource is provisioned.</Text>
  if (isLoading) return <Loading />
  if (error || !data) return <MessageBar intent="error"><MessageBarBody>{(error as Error)?.message}</MessageBarBody></MessageBar>
  return (
    <Card>
      <div style={{ display: 'grid', gap: 8 }}>
        {Object.entries(data.endpoints).map(([k, v]) => <CopyRow key={k} label={`Endpoint: ${k}`} value={v} />)}
        {Object.entries(data.keys).map(([k, v]) => <CopyRow key={k} label={`Key: ${k}`} value={v} secret extra={canRegenerate && /^key\d$/.test(k) ? (
          <Button disabled={regen.isPending} icon={<RefreshCw />} onClick={() => confirm(`Regenerate ${k}? The storage emulator restarts and apps using the old key stop working.`) && regen.mutate(k)}>{regen.isPending && regen.variables === k ? 'Regenerating…' : 'Regenerate'}</Button>) : undefined} />)}
        {canRegenerate && !data.keys.key2 && <Button disabled={regen.isPending} onClick={() => regen.mutate('key2')}>Create second key (key2)</Button>}
        {Object.entries(data.connection_strings).map(([k, v]) => <CopyRow key={k} label={`Connection string: ${k}`} value={v} secret />)}
      </div>
    </Card>
  )
}

function ResourceActivity({ r }: { r: Resource }) {
  const { data, isLoading } = useQuery({ queryKey: ['operations'], queryFn: apis.operations, refetchInterval: 5000 })
  if (isLoading) return <Loading />
  const mine = (data ?? []).filter(o => o.resource_id.toLowerCase() === r.id.toLowerCase())
  return (
    <Card style={{ padding: 0 }}>
      <Table aria-label="Activity log">
        <TableHeader><TableRow><TableHeaderCell>Time</TableHeaderCell><TableHeaderCell>Operation</TableHeaderCell><TableHeaderCell>Status</TableHeaderCell><TableHeaderCell>Message</TableHeaderCell></TableRow></TableHeader>
        <TableBody>
          {mine.map(o => (
            <TableRow key={o.id}>
              <TableCell>{new Date(o.started).toLocaleString()}</TableCell><TableCell>{o.kind}</TableCell>
              <TableCell><Badge appearance="tint" color={o.status === 'Succeeded' ? 'success' : o.status === 'Failed' ? 'danger' : 'warning'}>{o.status}</Badge></TableCell>
              <TableCell>{o.status === 'Failed' ? o.message : ''}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      {mine.length === 0 && <div style={{ padding: 12 }}><Text>No operations recorded for this resource.</Text></div>}
    </Card>
  )
}

function LogsBlade({ r, disabled }: { r: Resource; disabled: boolean }) {
  const { data, error, refetch, isFetching } = useQuery({ queryKey: ['logs', r.id.toLowerCase()], queryFn: () => apis.logs(r.id), enabled: !disabled })
  return (
    <Card>
      <Button size="small" icon={<RefreshCw />} onClick={() => refetch()} disabled={isFetching}>Refresh</Button>
      {error && <MessageBar intent="error"><MessageBarBody>{(error as Error).message}</MessageBarBody></MessageBar>}
      <pre style={{ margin: '8px 0 0', maxHeight: '60vh', overflow: 'auto', fontSize: 12 }}>{data ?? ''}</pre>
    </Card>
  )
}
