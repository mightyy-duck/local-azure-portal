import { useState } from 'react'
import { useMutation, useQuery } from '@tanstack/react-query'
import { Badge, Button, Field, Input, MessageBar, MessageBarBody, Select, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, Textarea } from '@fluentui/react-components'
import { Copy, Play, RefreshCw } from 'lucide-react'
import { dataCall, type Resource } from '../api'
import { notify } from '../events'
import { Card, Loading } from '../ui'

interface Fn { name: string; language: string; trigger: string; disabled: boolean; route: string; methods: string[] | null; authLevel: string }
interface Result { status: number; headers: Record<string, string>; body: string; elapsedMs: number }
const json = (b: unknown): RequestInit => ({ method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(b) })

export default function FunctionsList({ resource: r }: { resource: Resource }) {
  const stopped = r.properties.powerState !== 'Running'
  const fns = useQuery({ queryKey: ['fn-list', r.id, stopped], queryFn: () => dataCall<Fn[]>(r, 'functions'), retry: false })
  const [sel, setSel] = useState<Fn | null>(null)
  const url = (f: Fn) => `${(r.properties.ports?.main ? `http://localhost:${r.properties.ports.main}` : '')}/api/${f.route}`
  if (fns.isLoading) return <Loading />
  return (
    <div style={{ display: 'grid', gap: 12 }}>
      {fns.error && <MessageBar intent="error"><MessageBarBody>{(fns.error as Error).message}</MessageBarBody></MessageBar>}
      <Card style={{ padding: 0 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', padding: '8px 12px', alignItems: 'center' }}>
          <Text weight="semibold">Functions in this app</Text>
          <Button size="small" icon={<RefreshCw />} onClick={() => fns.refetch()}>Refresh</Button>
        </div>
        <Table aria-label="Functions">
          <TableHeader><TableRow><TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Trigger</TableHeaderCell><TableHeaderCell>Route / URL</TableHeaderCell><TableHeaderCell>Status</TableHeaderCell><TableHeaderCell /></TableRow></TableHeader>
          <TableBody>
            {(fns.data ?? []).map(f => (
              <TableRow key={f.name}>
                <TableCell>{f.name}</TableCell>
                <TableCell>{f.trigger}</TableCell>
                <TableCell>{f.trigger === 'httpTrigger' ? <code>{url(f)}</code> : '—'}</TableCell>
                <TableCell><Badge appearance="tint" color={f.disabled ? 'subtle' : 'success'}>{f.disabled ? 'Disabled' : 'Enabled'}</Badge></TableCell>
                <TableCell><Button size="small" icon={<Play />} onClick={() => setSel(f)}>Code + Test</Button></TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
        {fns.data?.length === 0 && <div style={{ padding: 12 }}><Text>No functions yet. Open the Code blade to add an HTTP trigger or upload a zip.</Text></div>}
      </Card>
      {sel && <TestPanel key={sel.name} r={r} f={sel} url={url(sel)} />}
    </div>
  )
}

function TestPanel({ r, f, url }: { r: Resource; f: Fn; url: string }) {
  const http = f.trigger === 'httpTrigger'
  const [method, setMethod] = useState(f.methods?.[0]?.toUpperCase() ?? 'GET')
  const [query, setQuery] = useState('')
  const [body, setBody] = useState('')
  const [code, setCode] = useState('')
  const run = useMutation({
    mutationFn: () => dataCall<Result>(r, 'invoke', json(http ? { method, route: f.route, query, body, code } : { name: f.name, input: body })),
    onError: (e: Error) => notify('error', 'Invocation failed', e.message),
  })
  const res = run.data
  return (
    <Card style={{ display: 'grid', gap: 8 }}>
      <Text weight="semibold">Test {f.name}</Text>
      {http && <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
        <code style={{ flex: 1, overflowWrap: 'anywhere' }}>{url}</code>
        <Button size="small" icon={<Copy />} aria-label="Copy URL" onClick={() => { navigator.clipboard?.writeText(url); notify('info', 'Copied', url) }} />
      </div>}
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
        {http && <Field label="HTTP method"><Select value={method} onChange={(_, d) => setMethod(d.value)}>{['GET', 'POST', 'PUT', 'DELETE', 'PATCH'].map(m => <option key={m}>{m}</option>)}</Select></Field>}
        {http && <Field label="Query (a=1&b=2)"><Input value={query} onChange={(_, d) => setQuery(d.value)} /></Field>}
        {http && f.authLevel && f.authLevel !== 'anonymous' && <Field label={`Function key (${f.authLevel})`}><Input value={code} onChange={(_, d) => setCode(d.value)} placeholder="from the Connection tab" /></Field>}
      </div>
      <Field label={http ? 'Request body' : 'Input'}><Textarea value={body} onChange={(_, d) => setBody(d.value)} rows={3} style={{ fontFamily: 'monospace' }} /></Field>
      <div><Button appearance="primary" icon={<Play />} disabled={run.isPending} onClick={() => run.mutate()}>{run.isPending ? 'Running…' : 'Run'}</Button></div>
      {res && (
        <div style={{ display: 'grid', gap: 4 }}>
          <Text><Badge appearance="filled" color={res.status < 300 ? 'success' : res.status < 500 ? 'warning' : 'danger'}>{res.status}</Badge> in {res.elapsedMs} ms</Text>
          <pre style={{ margin: 0, padding: 8, background: 'rgba(128,128,128,0.12)', borderRadius: 4, overflow: 'auto', maxHeight: 260 }}>{res.body || '(empty body)'}</pre>
          {Object.keys(res.headers).length > 0 && <details><summary>Response headers</summary><pre>{Object.entries(res.headers).map(([k, v]) => `${k}: ${v}`).join('\n')}</pre></details>}
          <Text size={200}>Function output also appears in the Logs tab.</Text>
        </div>
      )}
    </Card>
  )
}
