import { Fragment, useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Input, MessageBar, MessageBarBody, Tab, TabList, Table, TableBody, TableCell, TableHeader, TableHeaderCell,
  TableRow, Text, Textarea, tokens,
} from '@fluentui/react-components'
import { Download, FileText, Folder, Info, Plus, RefreshCw, Trash2, Upload } from 'lucide-react'
import { dataCall, dataUrl, Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

type Kind = 'blobs' | 'queues' | 'tables'

export default function StorageExplorer({ resource }: { resource: Resource }) {
  const [kind, setKind] = useState<Kind>('blobs')
  return (
    <div style={{ display: 'grid', gap: 12 }}>
      <Text size={500} weight="semibold">Storage browser</Text>
      <TabList selectedValue={kind} onTabSelect={(_, d) => setKind(d.value as Kind)}>
        <Tab value="blobs">Blob containers</Tab><Tab value="queues">Queues</Tab><Tab value="tables">Tables</Tab>
      </TabList>
      {kind === 'blobs' && <Blobs r={resource} />}
      {kind === 'queues' && <Queues r={resource} />}
      {kind === 'tables' && <Tables r={resource} />}
    </div>
  )
}

function useErr() {
  return (e: unknown) => notify('error', 'Storage request failed', (e as Error).message)
}

function Toolbar({ children }: { children: React.ReactNode }) {
  return <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>{children}</div>
}

function NameList({ title, items, selected, onSelect, onCreate, onDelete }: {
  title: string; items: string[]; selected?: string; onSelect: (n: string) => void; onCreate: (n: string) => void; onDelete: (n: string) => void
}) {
  const [name, setName] = useState('')
  return (
    <Card style={{ width: 240, flexShrink: 0, padding: 8 }}>
      <Text weight="semibold" block style={{ padding: 4 }}>{title}</Text>
      <form onSubmit={e => { e.preventDefault(); if (name) { onCreate(name); setName('') } }} style={{ display: 'flex', gap: 4, marginBottom: 8 }}>
        <Input size="small" value={name} onChange={(_, d) => setName(d.value)} placeholder="new name" style={{ flex: 1 }} />
        <Button size="small" icon={<Plus />} type="submit" aria-label={`Add ${title}`} />
      </form>
      {items.length === 0 && <Text size={200}>None</Text>}
      {items.map(n => (
        <div key={n} onClick={() => onSelect(n)} style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '2px 8px', cursor: 'pointer',
          background: n === selected ? tokens.colorNeutralBackground1Selected : undefined }}>
          <span>{n}</span>
          <Button size="small" appearance="subtle" icon={<Trash2 />} aria-label={`Delete ${n}`} onClick={e => { e.stopPropagation(); if (confirm(`Delete ${n}?`)) onDelete(n) }} />
        </div>
      ))}
    </Card>
  )
}

// ---------------- Blobs ----------------
function Blobs({ r }: { r: Resource }) {
  const qc = useQueryClient(); const onError = useErr()
  const [container, setContainer] = useState<string>()
  const [prefix, setPrefix] = useState('')
  const [preview, setPreview] = useState<{ name: string; text: string } | null>(null)
  const [propsOf, setPropsOf] = useState<string | null>(null)
  const file = useRef<HTMLInputElement>(null)
  const containers = useQuery({ queryKey: ['blobc', r.id], queryFn: () => dataCall<{ name: string }[]>(r, 'containers') })
  const blobs = useQuery({
    queryKey: ['blobs', r.id, container, prefix], enabled: !!container,
    queryFn: () => dataCall<{ blobs: { name: string; size: number; contentType: string; lastModified: string }[]; prefixes: string[] }>(r, `containers/${container}/blobs?prefix=${encodeURIComponent(prefix)}`),
  })
  const refresh = () => { qc.invalidateQueries({ queryKey: ['blobc', r.id] }); qc.invalidateQueries({ queryKey: ['blobs', r.id] }) }
  const createC = useMutation({ mutationFn: (n: string) => dataCall(r, `containers/${n}`, { method: 'PUT' }), onSuccess: refresh, onError })
  const delC = useMutation({ mutationFn: (n: string) => dataCall(r, `containers/${n}`, { method: 'DELETE' }), onSuccess: () => { setContainer(undefined); refresh() }, onError })
  const upload = useMutation({
    mutationFn: async (f: File) => dataCall(r, `containers/${container}/blob?name=${encodeURIComponent(prefix + f.name)}`, { method: 'PUT', body: f, headers: { 'Content-Type': f.type || 'application/octet-stream' } }),
    onSuccess: () => { notify('success', 'Upload complete'); refresh() }, onError,
  })
  const delB = useMutation({ mutationFn: (n: string) => dataCall(r, `containers/${container}/blob?name=${encodeURIComponent(n)}`, { method: 'DELETE' }), onSuccess: refresh, onError })
  const open = async (name: string) => {
    try {
      const t = await dataCall<string>(r, `containers/${container}/blob?name=${encodeURIComponent(name)}`)
      setPreview({ name, text: typeof t === 'string' ? t.slice(0, 100_000) : JSON.stringify(t, null, 2) })
    } catch (e) { onError(e) }
  }
  return (
    <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start' }}>
      <NameList title="Containers" items={(containers.data ?? []).map(c => c.name)} selected={container}
        onSelect={c => { setContainer(c); setPrefix(''); setPreview(null) }} onCreate={n => createC.mutate(n)} onDelete={n => delC.mutate(n)} />
      <div style={{ flex: 1, display: 'grid', gap: 8, minWidth: 0 }}>
        {!container && <Text>Select or create a container.</Text>}
        {container && <>
          <Toolbar>
            <Text weight="semibold">{container}/{prefix}</Text>
            {prefix && <Button size="small" onClick={() => setPrefix(prefix.replace(/[^/]*\/$/, ''))}>Up</Button>}
            <input ref={file} type="file" hidden onChange={e => { const f = e.target.files?.[0]; if (f) upload.mutate(f); e.target.value = '' }} />
            <Button size="small" icon={<Upload />} onClick={() => file.current?.click()}>Upload</Button>
            <Button size="small" icon={<RefreshCw />} onClick={refresh}>Refresh</Button>
            <AccessLevel r={r} container={container} />
          </Toolbar>
          <Card style={{ padding: 0 }}>
            <Table size="small" aria-label="Blobs">
              <TableHeader><TableRow><TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Size</TableHeaderCell><TableHeaderCell>Modified</TableHeaderCell><TableHeaderCell /></TableRow></TableHeader>
              <TableBody>
                {(blobs.data?.prefixes ?? []).map(p => (
                  <TableRow key={p} onClick={() => setPrefix(p)} style={{ cursor: 'pointer' }}>
                    <TableCell><Folder /> {p.slice(prefix.length)}</TableCell><TableCell /><TableCell /><TableCell />
                  </TableRow>
                ))}
                {(blobs.data?.blobs ?? []).map(b => (
                  <TableRow key={b.name}>
                    <TableCell><FileText /> <a href="#" onClick={e => { e.preventDefault(); open(b.name) }}>{b.name.slice(prefix.length)}</a></TableCell>
                    <TableCell>{b.size?.toLocaleString()} B</TableCell><TableCell>{b.lastModified}</TableCell>
                    <TableCell>
                      <a href={dataUrl(r, `containers/${container}/blob?name=${encodeURIComponent(b.name)}`)} download={b.name.split('/').pop()}><Button size="small" appearance="subtle" icon={<Download />} aria-label={`Download ${b.name}`} /></a>
                      <Button size="small" appearance="subtle" icon={<Info />} aria-label={`Properties of ${b.name}`} title="Properties and metadata" onClick={() => setPropsOf(b.name)} />
                      <Button size="small" appearance="subtle" icon={<Trash2 />} aria-label={`Delete ${b.name}`} onClick={() => confirm(`Delete ${b.name}?`) && delB.mutate(b.name)} />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
            {blobs.data && blobs.data.blobs.length + blobs.data.prefixes.length === 0 && <div style={{ padding: 12 }}><Text>No blobs here.</Text></div>}
          </Card>
          {propsOf && <BlobProps key={propsOf} r={r} container={container} name={propsOf} onClose={() => setPropsOf(null)} />}
          {preview && <Card><Text weight="semibold" block>{preview.name}</Text><pre style={{ maxHeight: 300, overflow: 'auto', fontSize: 12 }}>{preview.text}</pre></Card>}
        </>}
      </div>
    </div>
  )
}

function AccessLevel({ r, container }: { r: Resource; container: string }) {
  const qc = useQueryClient(); const onError = useErr()
  const q = useQuery({ queryKey: ['access', r.id, container], queryFn: () => dataCall<{ access: string }>(r, `containers/${container}/access`) })
  const set = useMutation({
    mutationFn: (access: string) => dataCall(r, `containers/${container}/access`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ access }) }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['access', r.id, container] }); notify('success', 'Access level updated') }, onError,
  })
  return (
    <label style={{ display: 'inline-flex', gap: 6, alignItems: 'center', marginLeft: 'auto', fontSize: 12 }}>
      Public access level
      <select value={q.data?.access ?? 'private'} disabled={set.isPending} onChange={e => set.mutate(e.target.value)}>
        <option value="private">Private (no anonymous access)</option>
        <option value="blob">Blob (anonymous read for blobs)</option>
        <option value="container">Container (anonymous read and list)</option>
      </select>
    </label>
  )
}

interface BlobPropsData { contentType: string; size: number; etag: string; lastModified: string; blobType: string; accessTier: string; leaseState: string; cacheControl: string; contentEncoding: string; metadata: Record<string, string> }
function BlobProps({ r, container, name, onClose }: { r: Resource; container: string; name: string; onClose: () => void }) {
  const qc = useQueryClient(); const onError = useErr()
  const q = useQuery({ queryKey: ['blobprops', r.id, container, name], queryFn: () => dataCall<BlobPropsData>(r, `containers/${container}/blob/properties?name=${encodeURIComponent(name)}`) })
  const [form, setForm] = useState<{ contentType: string; cacheControl: string; meta: [string, string][] } | null>(null)
  const f = form ?? (q.data ? { contentType: q.data.contentType, cacheControl: q.data.cacheControl, meta: Object.entries(q.data.metadata) as [string, string][] } : null)
  const save = useMutation({
    mutationFn: () => dataCall(r, `containers/${container}/blob/properties?name=${encodeURIComponent(name)}`, {
      method: 'PUT', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ contentType: f!.contentType, cacheControl: f!.cacheControl, metadata: Object.fromEntries(f!.meta.filter(([k]) => k)) }),
    }),
    onSuccess: () => { notify('success', 'Properties saved'); setForm(null); qc.invalidateQueries({ queryKey: ['blobprops', r.id] }); qc.invalidateQueries({ queryKey: ['blobs', r.id] }) }, onError,
  })
  if (!q.data || !f) return <Card><Text>Loading properties…</Text></Card>
  const d = q.data
  const set = (patch: Partial<typeof f>) => setForm({ ...f, ...patch })
  const ro: [string, string][] = [['Size', `${d.size.toLocaleString()} B`], ['Blob type', d.blobType], ['Access tier', d.accessTier || '—'], ['Lease state', d.leaseState || '—'], ['ETag', d.etag], ['Last modified', d.lastModified]]
  return (
    <Card style={{ display: 'grid', gap: 8 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between' }}><Text weight="semibold">Properties: {name}</Text><Button size="small" onClick={onClose}>Close</Button></div>
      <div style={{ display: 'grid', gridTemplateColumns: '140px 1fr', rowGap: 4 }}>
        {ro.map(([k, v]) => <Fragment key={k}><Text style={{ color: tokens.colorNeutralForeground3 }}>{k}</Text><Text style={{ fontFamily: 'monospace' }}>{v}</Text></Fragment>)}
      </div>
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
        <Input style={{ flex: 1, minWidth: 200 }} value={f.contentType} onChange={(_, x) => set({ contentType: x.value })} placeholder="Content type" />
        <Input style={{ flex: 1, minWidth: 200 }} value={f.cacheControl} onChange={(_, x) => set({ cacheControl: x.value })} placeholder="Cache-Control" />
      </div>
      <Text weight="semibold">Metadata</Text>
      {f.meta.map(([k, v], i) => (
        <div key={i} style={{ display: 'flex', gap: 8 }}>
          <Input value={k} placeholder="name" onChange={(_, x) => set({ meta: f.meta.map((m, j) => (j === i ? [x.value, m[1]] : m)) as [string, string][] })} />
          <Input style={{ flex: 1 }} value={v} placeholder="value" onChange={(_, x) => set({ meta: f.meta.map((m, j) => (j === i ? [m[0], x.value] : m)) as [string, string][] })} />
          <Button icon={<Trash2 />} aria-label="Remove metadata" onClick={() => set({ meta: f.meta.filter((_, j) => j !== i) })} />
        </div>
      ))}
      <div style={{ display: 'flex', gap: 8 }}>
        <Button icon={<Plus />} onClick={() => set({ meta: [...f.meta, ['', '']] })}>Add metadata</Button>
        <Button appearance="primary" disabled={save.isPending} onClick={() => save.mutate()}>Save</Button>
      </div>
    </Card>
  )
}

// ---------------- Queues ----------------
function Queues({ r }: { r: Resource }) {
  const qc = useQueryClient(); const onError = useErr()
  const [queue, setQueue] = useState<string>()
  const [text, setText] = useState('')
  const queues = useQuery({ queryKey: ['queues', r.id], queryFn: () => dataCall<{ name: string }[]>(r, 'queues') })
  const msgs = useQuery({ queryKey: ['qmsgs', r.id, queue], enabled: !!queue, queryFn: () => dataCall<{ id: string; insertionTime: string; dequeueCount: number; text: string }[]>(r, `queues/${queue}/messages`) })
  const refresh = () => { qc.invalidateQueries({ queryKey: ['queues', r.id] }); qc.invalidateQueries({ queryKey: ['qmsgs', r.id] }) }
  const create = useMutation({ mutationFn: (n: string) => dataCall(r, `queues/${n}`, { method: 'PUT' }), onSuccess: refresh, onError })
  const del = useMutation({ mutationFn: (n: string) => dataCall(r, `queues/${n}`, { method: 'DELETE' }), onSuccess: () => { setQueue(undefined); refresh() }, onError })
  const send = useMutation({ mutationFn: () => dataCall(r, `queues/${queue}/messages`, { method: 'POST', body: text, headers: { 'Content-Type': 'text/plain' } }), onSuccess: () => { setText(''); refresh() }, onError })
  const clear = useMutation({ mutationFn: () => dataCall(r, `queues/${queue}/messages`, { method: 'DELETE' }), onSuccess: refresh, onError })
  return (
    <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start' }}>
      <NameList title="Queues" items={(queues.data ?? []).map(q => q.name)} selected={queue} onSelect={setQueue} onCreate={n => create.mutate(n)} onDelete={n => del.mutate(n)} />
      <div style={{ flex: 1, display: 'grid', gap: 8 }}>
        {!queue && <Text>Select or create a queue.</Text>}
        {queue && <>
          <Toolbar>
            <Input value={text} onChange={(_, d) => setText(d.value)} placeholder="Message text" style={{ minWidth: 280 }} />
            <Button appearance="primary" disabled={!text || send.isPending} onClick={() => send.mutate()}>Add message</Button>
            <Button onClick={() => confirm('Clear all messages?') && clear.mutate()}>Clear queue</Button>
            <Button icon={<RefreshCw />} onClick={refresh}>Refresh</Button>
          </Toolbar>
          <Card style={{ padding: 0 }}>
            <Table size="small" aria-label="Messages">
              <TableHeader><TableRow><TableHeaderCell>Message</TableHeaderCell><TableHeaderCell>Inserted</TableHeaderCell><TableHeaderCell>Dequeues</TableHeaderCell></TableRow></TableHeader>
              <TableBody>{(msgs.data ?? []).map(m => <TableRow key={m.id}><TableCell>{m.text}</TableCell><TableCell>{m.insertionTime}</TableCell><TableCell>{m.dequeueCount}</TableCell></TableRow>)}</TableBody>
            </Table>
            {msgs.data?.length === 0 && <div style={{ padding: 12 }}><Text>Queue is empty (peek shows up to 32 messages).</Text></div>}
          </Card>
        </>}
      </div>
    </div>
  )
}

// ---------------- Tables ----------------
function Tables({ r }: { r: Resource }) {
  const qc = useQueryClient(); const onError = useErr()
  const [table, setTable] = useState<string>()
  const [filter, setFilter] = useState('')
  const [json, setJson] = useState('{\n  "PartitionKey": "p1",\n  "RowKey": "1"\n}')
  const tables = useQuery({ queryKey: ['tables', r.id], queryFn: () => dataCall<{ name: string }[]>(r, 'tables') })
  const ents = useQuery({ queryKey: ['ents', r.id, table, filter], enabled: !!table, queryFn: () => dataCall<Record<string, unknown>[]>(r, `tables/${table}/entities?filter=${encodeURIComponent(filter)}`) })
  const refresh = () => { qc.invalidateQueries({ queryKey: ['tables', r.id] }); qc.invalidateQueries({ queryKey: ['ents', r.id] }) }
  const create = useMutation({ mutationFn: (n: string) => dataCall(r, `tables/${n}`, { method: 'PUT' }), onSuccess: refresh, onError })
  const del = useMutation({ mutationFn: (n: string) => dataCall(r, `tables/${n}`, { method: 'DELETE' }), onSuccess: () => { setTable(undefined); refresh() }, onError })
  const add = useMutation({ mutationFn: () => dataCall(r, `tables/${table}/entities`, { method: 'POST', body: json, headers: { 'Content-Type': 'application/json' } }), onSuccess: refresh, onError })
  const delE = useMutation({ mutationFn: (e: Record<string, unknown>) => dataCall(r, `tables/${table}/entities?pk=${encodeURIComponent(String(e.PartitionKey))}&rk=${encodeURIComponent(String(e.RowKey))}`, { method: 'DELETE' }), onSuccess: refresh, onError })
  const cols = [...new Set((ents.data ?? []).flatMap(e => Object.keys(e)).filter(k => k !== 'odata.etag'))]
  return (
    <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start' }}>
      <NameList title="Tables" items={(tables.data ?? []).map(t => t.name)} selected={table} onSelect={setTable} onCreate={n => create.mutate(n)} onDelete={n => del.mutate(n)} />
      <div style={{ flex: 1, display: 'grid', gap: 8, minWidth: 0 }}>
        {!table && <Text>Select or create a table.</Text>}
        {table && <>
          <Toolbar>
            <Input value={filter} onChange={(_, d) => setFilter(d.value)} placeholder="OData filter, e.g. PartitionKey eq 'p1'" style={{ minWidth: 320 }} />
            <Button icon={<RefreshCw />} onClick={refresh}>Query</Button>
          </Toolbar>
          <Card style={{ padding: 0, overflow: 'auto' }}>
            <Table size="small" aria-label="Entities">
              <TableHeader><TableRow>{cols.map(c => <TableHeaderCell key={c}>{c}</TableHeaderCell>)}<TableHeaderCell /></TableRow></TableHeader>
              <TableBody>{(ents.data ?? []).map((e, i): React.ReactNode => (
                <TableRow key={i}>{cols.map(c => <TableCell key={c}>{String(e[c] ?? '')}</TableCell>)}
                  <TableCell><Button size="small" appearance="subtle" icon={<Trash2 />} aria-label="Delete entity" onClick={() => delE.mutate(e)} /></TableCell></TableRow>))}
              </TableBody>
            </Table>
            {ents.data?.length === 0 && <div style={{ padding: 12 }}><Text>No entities.</Text></div>}
          </Card>
          <Card>
            <Text weight="semibold" block>Insert entity (JSON)</Text>
            <Textarea value={json} onChange={(_, d) => setJson(d.value)} rows={5} style={{ width: '100%', fontFamily: 'monospace' }} />
            <Button appearance="primary" onClick={() => add.mutate()} disabled={add.isPending}>Insert</Button>
            {add.error ? <MessageBar intent="error"><MessageBarBody>{(add.error as Error).message}</MessageBarBody></MessageBar> : null}
          </Card>
        </>}
      </div>
    </div>
  )
}
