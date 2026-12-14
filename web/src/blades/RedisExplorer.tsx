import { useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Badge, Button, Field, Input, Tab, TabList, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, Textarea, tokens,
} from '@fluentui/react-components'
import { Plus, RefreshCw, Trash2 } from 'lucide-react'
import { dataCall, type Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

type View = 'keys' | 'console' | 'stats'
interface KeyRow { key: string; type: string; ttl: number }
interface KeyList { cursor: string; keys: KeyRow[]; dbsize: number }
interface KeyValue { key: string; type: string; ttl: number; value: unknown }

export default function RedisExplorer({ resource }: { resource: Resource }) {
  const [tab, setTab] = useState<View>('keys')
  return (
    <div style={{ display: 'grid', gap: 12 }}>
      <TabList selectedValue={tab} onTabSelect={(_, d) => setTab(d.value as View)}>
        <Tab value="keys">Key browser</Tab><Tab value="console">Console</Tab><Tab value="stats">Metrics</Tab>
      </TabList>
      {tab === 'keys' && <Keys r={resource} />}
      {tab === 'console' && <Console r={resource} />}
      {tab === 'stats' && <Stats r={resource} />}
    </div>
  )
}

function Keys({ r }: { r: Resource }) {
  const qc = useQueryClient()
  const [match, setMatch] = useState('*')
  const [applied, setApplied] = useState('*')
  const [sel, setSel] = useState<string>()
  const [form, setForm] = useState({ name: '', value: '', ttl: '' })
  const list = useQuery({
    queryKey: ['redis', r.id, 'keys', applied],
    queryFn: async () => {
      // SCAN may return few keys per page: follow the cursor until we have a screenful
      let cursor = '0'; const all: KeyRow[] = []; let dbsize = 0
      for (let i = 0; i < 20; i++) {
        const p = await dataCall<KeyList>(r, `keys?cursor=${cursor}&match=${encodeURIComponent(applied)}`)
        all.push(...p.keys); dbsize = p.dbsize; cursor = p.cursor
        if (cursor === '0' || all.length >= 200) break
      }
      return { keys: all, dbsize, more: cursor !== '0' }
    },
  })
  const refresh = () => qc.invalidateQueries({ queryKey: ['redis', r.id] })
  const del = useMutation({
    mutationFn: (k: string) => dataCall(r, `key?name=${encodeURIComponent(k)}`, { method: 'DELETE' }),
    onSuccess: () => { setSel(undefined); refresh() },
    onError: (e: Error) => notify('error', 'Delete failed', e.message),
  })
  const set = useMutation({
    mutationFn: () => dataCall(r, 'key', { method: 'PUT', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ name: form.name, value: form.value, ttl: form.ttl ? Number(form.ttl) : 0 }) }),
    onSuccess: () => { notify('success', `Saved ${form.name}`); setSel(form.name); setForm({ name: '', value: '', ttl: '' }); refresh() },
    onError: (e: Error) => notify('error', 'Save failed', e.message),
  })
  return (
    <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start', flexWrap: 'wrap' }}>
      <div style={{ flex: '1 1 420px', display: 'grid', gap: 8, minWidth: 0 }}>
        <form style={{ display: 'flex', gap: 8 }} onSubmit={e => { e.preventDefault(); setApplied(match || '*') }}>
          <Input value={match} onChange={(_, d) => setMatch(d.value)} placeholder="Filter pattern, e.g. user:*" style={{ flex: 1 }} />
          <Button type="submit">Search</Button>
          <Button icon={<RefreshCw />} aria-label="Refresh" onClick={refresh} />
        </form>
        <Card style={{ padding: 0 }}>
          <Table size="small" aria-label="Keys">
            <TableHeader><TableRow><TableHeaderCell>Key</TableHeaderCell><TableHeaderCell>Type</TableHeaderCell><TableHeaderCell>TTL</TableHeaderCell><TableHeaderCell /></TableRow></TableHeader>
            <TableBody>
              {(list.data?.keys ?? []).map(k => (
                <TableRow key={k.key} onClick={() => setSel(k.key)} style={{ cursor: 'pointer', fontWeight: sel === k.key ? 600 : 400 }}>
                  <TableCell style={{ fontFamily: 'monospace' }}>{k.key}</TableCell>
                  <TableCell><Badge appearance="tint">{k.type}</Badge></TableCell>
                  <TableCell>{k.ttl < 0 ? '—' : `${k.ttl}s`}</TableCell>
                  <TableCell><Button size="small" appearance="subtle" icon={<Trash2 />} aria-label={`Delete ${k.key}`}
                    onClick={e => { e.stopPropagation(); if (confirm(`Delete key ${k.key}?`)) del.mutate(k.key) }} /></TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          {list.data && <div style={{ padding: 8 }}><Text size={200}>{list.data.keys.length} shown of {list.data.dbsize} keys{list.data.more ? ' (narrow the filter to see more)' : ''}</Text></div>}
          {list.data?.keys.length === 0 && <div style={{ padding: 12 }}><Text>No keys.</Text></div>}
        </Card>
        {sel && <KeyDetail r={r} name={sel} />}
      </div>
      <Card style={{ flex: '0 0 300px', display: 'grid', gap: 8 }}>
        <Text weight="semibold">Add string key</Text>
        <Field label="Key" required><Input value={form.name} onChange={(_, d) => setForm(f => ({ ...f, name: d.value }))} /></Field>
        <Field label="Value"><Textarea rows={3} value={form.value} onChange={(_, d) => setForm(f => ({ ...f, value: d.value }))} /></Field>
        <Field label="Expires in (seconds, optional)"><Input type="number" value={form.ttl} onChange={(_, d) => setForm(f => ({ ...f, ttl: d.value }))} /></Field>
        <Button appearance="primary" icon={<Plus />} disabled={!form.name || set.isPending} onClick={() => set.mutate()}>Save</Button>
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Other types (hash, list, set…) can be created in the Console tab.</Text>
      </Card>
    </div>
  )
}

function KeyDetail({ r, name }: { r: Resource; name: string }) {
  const q = useQuery({ queryKey: ['redis', r.id, 'key', name], queryFn: () => dataCall<KeyValue>(r, `key?name=${encodeURIComponent(name)}`), retry: false })
  if (q.error) return <Card><Text>{(q.error as Error).message}</Text></Card>
  if (!q.data) return null
  const v = q.data
  // hash / zset come back as flat arrays; show them as pairs
  const pairs = (v.type === 'hash' || v.type === 'zset') && Array.isArray(v.value)
    ? (v.value as string[]).reduce<[string, string][]>((acc, x, i, a) => (i % 2 ? acc : [...acc, [x, a[i + 1]]]), []) : null
  return (
    <Card style={{ display: 'grid', gap: 6 }}>
      <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
        <Text weight="semibold" style={{ fontFamily: 'monospace' }}>{v.key}</Text><Badge appearance="tint">{v.type}</Badge>
        <Text size={200}>{v.ttl < 0 ? 'no expiry' : `expires in ${v.ttl}s`}</Text>
      </div>
      {pairs ? (
        <Table size="small"><TableHeader><TableRow><TableHeaderCell>{v.type === 'hash' ? 'Field' : 'Member'}</TableHeaderCell><TableHeaderCell>{v.type === 'hash' ? 'Value' : 'Score'}</TableHeaderCell></TableRow></TableHeader>
          <TableBody>{pairs.map(([a, b]) => <TableRow key={a}><TableCell style={{ fontFamily: 'monospace' }}>{a}</TableCell><TableCell style={{ fontFamily: 'monospace' }}>{b}</TableCell></TableRow>)}</TableBody></Table>
      ) : (
        <pre style={{ margin: 0, fontSize: 12, maxHeight: 260, overflow: 'auto' }}>{typeof v.value === 'string' ? v.value : JSON.stringify(v.value, null, 2)}</pre>
      )}
    </Card>
  )
}

/** Split a console line into arguments, honouring "double" and 'single' quotes. */
export function splitArgs(line: string): string[] {
  const out: string[] = []
  const re = /"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|(\S+)/g
  let m: RegExpExecArray | null
  while ((m = re.exec(line))) out.push((m[1] ?? m[2] ?? m[3]).replace(/\\(["'\\])/g, '$1'))
  return out
}

function fmt(v: unknown, depth = 0): string {
  if (v === null || v === undefined) return '(nil)'
  if (typeof v === 'number') return `(integer) ${v}`
  if (typeof v === 'string') return depth ? `"${v}"` : v
  if (Array.isArray(v)) return v.length ? v.map((x, i) => `${i + 1}) ${fmt(x, depth + 1)}`).join('\n') : '(empty array)'
  return JSON.stringify(v)
}

function Console({ r }: { r: Resource }) {
  const [line, setLine] = useState('')
  const [log, setLog] = useState<{ cmd: string; out: string; err?: boolean }[]>([])
  const hist = useRef<string[]>([]); const pos = useRef(0)
  const run = useMutation({
    mutationFn: (cmd: string) => dataCall<{ reply?: unknown; error?: string }>(r, 'command', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ args: splitArgs(cmd) }) }),
    onSuccess: (res, cmd) => setLog(l => [...l, res.error ? { cmd, out: res.error, err: true } : { cmd, out: fmt(res.reply) }]),
    onError: (e: Error, cmd) => setLog(l => [...l, { cmd, out: e.message, err: true }]),
  })
  const submit = () => {
    if (!line.trim()) return
    hist.current.push(line); pos.current = hist.current.length
    run.mutate(line); setLine('')
  }
  return (
    <Card style={{ display: 'grid', gap: 8 }}>
      <pre style={{ margin: 0, minHeight: 200, maxHeight: '50vh', overflow: 'auto', fontSize: 12, background: tokens.colorNeutralBackground3, padding: 8, borderRadius: 4 }}>
        {log.length === 0 && 'Type a Redis command, e.g.  SET hello world   then   GET hello\n'}
        {log.map((l, i) => <div key={i}><span style={{ color: tokens.colorBrandForeground1 }}>&gt; {l.cmd}</span>{'\n'}<span style={{ color: l.err ? tokens.colorPaletteRedForeground1 : undefined }}>{l.out}</span></div>)}
      </pre>
      <div style={{ display: 'flex', gap: 8 }}>
        <Input style={{ flex: 1, fontFamily: 'monospace' }} value={line} onChange={(_, d) => setLine(d.value)} placeholder="Command (Enter to run, ↑/↓ history)"
          onKeyDown={e => {
            if (e.key === 'Enter') submit()
            if (e.key === 'ArrowUp' && pos.current > 0) { pos.current--; setLine(hist.current[pos.current]) }
            if (e.key === 'ArrowDown' && pos.current < hist.current.length) { pos.current++; setLine(hist.current[pos.current] ?? '') }
          }} />
        <Button appearance="primary" disabled={run.isPending} onClick={submit}>Run</Button>
        <Button onClick={() => setLog([])}>Clear</Button>
      </div>
      <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Like Azure's console, server-admin commands (SHUTDOWN, CONFIG, MONITOR, SUBSCRIBE…) are disabled.</Text>
    </Card>
  )
}

function Stats({ r }: { r: Resource }) {
  const q = useQuery({ queryKey: ['redis', r.id, 'info'], queryFn: () => dataCall<Record<string, string | number>>(r, 'info'), refetchInterval: 5000 })
  const i = q.data
  const hits = Number(i?.keyspace_hits ?? 0), miss = Number(i?.keyspace_misses ?? 0)
  const tiles: [string, string][] = i ? [
    ['Used memory', String(i.used_memory_human)], ['Peak memory', String(i.used_memory_peak_human)], ['Keys', String(i.dbsize)],
    ['Connected clients', String(i.connected_clients)], ['Commands processed', String(i.total_commands_processed)], ['Ops / sec', String(i.instantaneous_ops_per_sec)],
    ['Cache hit ratio', hits + miss ? `${Math.round((hits / (hits + miss)) * 100)}%` : '—'], ['Evicted keys', String(i.evicted_keys)],
    ['Uptime', `${Math.floor(Number(i.uptime_in_seconds) / 60)} min`], ['Redis version', String(i.redis_version)],
  ] : []
  return (
    <Card>
      <div style={{ display: 'flex', justifyContent: 'space-between' }}><Text weight="semibold">Live metrics (from INFO, refreshes every 5 s)</Text>
        <Button size="small" icon={<RefreshCw />} onClick={() => q.refetch()}>Refresh</Button></div>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(170px, 1fr))', gap: 12, marginTop: 8 }}>
        {tiles.map(([k, v]) => <div key={k}><Text size={200} block style={{ color: tokens.colorNeutralForeground3 }}>{k}</Text><Text size={500} weight="semibold">{v}</Text></div>)}
      </div>
    </Card>
  )
}
