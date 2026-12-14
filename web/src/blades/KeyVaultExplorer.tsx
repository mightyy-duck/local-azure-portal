import { useEffect, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Badge, Button, Field, Input, MessageBar, MessageBarBody, Select, Switch, Tab, TabList, Table, TableBody, TableCell,
  TableHeader, TableHeaderCell, TableRow, Text, Textarea,
} from '@fluentui/react-components'
import { Eye, Plus, RefreshCw, Trash2, Undo2 } from 'lucide-react'
import { dataCall, Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

type Kind = 'secrets' | 'keys' | 'certificates'
interface Item { id: string; attributes: { enabled?: boolean; created?: number; updated?: number; exp?: number; nbf?: number }; tags?: Record<string, string>; contentType?: string }
const nameOf = (id: string) => id.split('/')[4]
const versionOf = (id: string) => id.split('/')[5]
const statusOf = (a: Item['attributes']) => {
  const now = Date.now() / 1000
  if (a.enabled === false) return { label: 'Disabled', color: 'subtle' as const }
  if (a.exp && a.exp < now) return { label: 'Expired', color: 'danger' as const }
  if (a.nbf && a.nbf > now) return { label: 'Not yet active', color: 'warning' as const }
  return { label: 'Enabled', color: 'success' as const }
}
const toLocalInput = (s?: number) => (s ? new Date(s * 1000 - new Date().getTimezoneOffset() * 60000).toISOString().slice(0, 16) : '')
const fromLocalInput = (v: string) => (v ? Math.floor(new Date(v).getTime() / 1000) : null)
const when = (s?: number) => (s ? new Date(s * 1000).toLocaleString() : '')

async function listAll(r: Resource, path: string): Promise<Item[]> {
  const out: Item[] = []
  let next: string | undefined = path
  for (let i = 0; next && i < 20; i++) {
    const page: { value: Item[]; nextLink?: string } = await dataCall(r, next)
    // keys are listed with `kid` instead of `id`
    out.push(...page.value.map(v => ({ ...v, id: v.id ?? (v as unknown as { kid: string }).kid })))
    next = page.nextLink ? page.nextLink.replace(/^https?:\/\/[^/]+\//, '').replace(/([?&])api-version=[^&]*&?/, '$1') : undefined
  }
  return out
}

export default function KeyVaultExplorer({ resource }: { resource: Resource }) {
  const [kind, setKind] = useState<Kind>('secrets')
  return (
    <div style={{ display: 'grid', gap: 12 }}>
      <MessageBar intent="warning"><MessageBarBody>Development emulator (Lowkey Vault). Data is stored unencrypted in a local Docker volume. Do not store real production secrets here.</MessageBarBody></MessageBar>
      <TabList selectedValue={kind} onTabSelect={(_, d) => setKind(d.value as Kind)}>
        <Tab value="secrets">Secrets</Tab><Tab value="keys">Keys</Tab><Tab value="certificates">Certificates</Tab>
      </TabList>
      <Pane key={kind} r={resource} kind={kind} />
    </div>
  )
}

function Pane({ r, kind }: { r: Resource; kind: Kind }) {
  const qc = useQueryClient()
  const onError = (e: unknown) => notify('error', 'Key Vault request failed', (e as Error).message)
  const [sel, setSel] = useState<string>()
  const [deleted, setDeleted] = useState(false)
  const [form, setForm] = useState({ name: '', value: '', contentType: '', kty: 'RSA', size: '2048', crv: 'P-256', subject: 'CN=local', months: '12' })
  const set = (k: keyof typeof form) => (_: unknown, d: { value: string }) => setForm(f => ({ ...f, [k]: d.value }))
  const list = useQuery({ queryKey: ['kv', r.id, kind, deleted ? 'deleted' : 'live'], queryFn: () => listAll(r, deleted ? `deleted${kind}` : kind) })
  const refresh = () => qc.invalidateQueries({ queryKey: ['kv', r.id] })

  const create = useMutation({
    mutationFn: async () => {
      const n = form.name
      if (kind === 'secrets') return dataCall(r, `secrets/${n}`, { method: 'PUT', body: JSON.stringify({ value: form.value, contentType: form.contentType || undefined }) })
      if (kind === 'keys') {
        const body = form.kty === 'RSA' ? { kty: 'RSA', key_size: Number(form.size) } : { kty: 'EC', crv: form.crv }
        return dataCall(r, `keys/${n}/create`, { method: 'POST', body: JSON.stringify(body) })
      }
      return dataCall(r, `certificates/${n}/create`, {
        method: 'POST',
        body: JSON.stringify({ policy: {
          key_props: { exportable: true, kty: 'RSA', key_size: 2048, reuse_key: false },
          secret_props: { contentType: 'application/x-pkcs12' },
          x509_props: { subject: form.subject, validity_months: Number(form.months) },
          issuer: { name: 'Self' },
        } }),
      })
    },
    onSuccess: () => { notify('success', `Created ${kind.slice(0, -1)} ${form.name}`); setForm(f => ({ ...f, name: '', value: '' })); refresh() },
    onError,
  })
  const del = useMutation({
    mutationFn: (n: string) => dataCall(r, `${kind}/${n}`, { method: 'DELETE' }),
    onSuccess: () => { setSel(undefined); refresh() }, onError,
  })

  const recover = useMutation({
    mutationFn: (n: string) => dataCall(r, `deleted${kind}/${n}/recover`, { method: 'POST' }),
    onSuccess: (_, n) => { notify('success', `Recovered ${n}`); refresh() }, onError,
  })
  const purge = useMutation({
    mutationFn: (n: string) => dataCall(r, `deleted${kind}/${n}`, { method: 'DELETE' }),
    onSuccess: (_, n) => { notify('success', `Permanently deleted ${n}`); refresh() }, onError,
  })

  const valid = /^[A-Za-z0-9-]{1,127}$/.test(form.name) && (kind !== 'secrets' || form.value !== '')
  return (
    <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start', flexWrap: 'wrap' }}>
      <div style={{ flex: '1 1 420px', display: 'grid', gap: 8, minWidth: 0 }}>
        <Card style={{ padding: 0 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: 4 }}>
            <Switch checked={deleted} onChange={(_, d) => { setDeleted(d.checked); setSel(undefined) }} label="Show deleted (recoverable)" />
            <Button size="small" appearance="subtle" icon={<RefreshCw />} onClick={refresh}>Refresh</Button>
          </div>
          <Table size="small" aria-label={kind}>
            <TableHeader><TableRow><TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Status</TableHeaderCell><TableHeaderCell>Updated</TableHeaderCell><TableHeaderCell /></TableRow></TableHeader>
            <TableBody>
              {(list.data ?? []).map(i => (
                <TableRow key={i.id} onClick={() => !deleted && setSel(nameOf(i.id))} style={{ cursor: deleted ? 'default' : 'pointer', fontWeight: sel === nameOf(i.id) ? 600 : 400 }}>
                  <TableCell>{nameOf(i.id)}</TableCell>
                  <TableCell><Badge appearance="tint" color={deleted ? 'danger' : statusOf(i.attributes).color}>{deleted ? 'Deleted' : statusOf(i.attributes).label}</Badge></TableCell>
                  <TableCell>{when(i.attributes.updated)}</TableCell>
                  <TableCell style={{ whiteSpace: 'nowrap' }}>
                    {deleted ? <>
                      <Button size="small" appearance="subtle" icon={<Undo2 />} onClick={() => recover.mutate(nameOf(i.id))}>Recover</Button>
                      <Button size="small" appearance="subtle" icon={<Trash2 />} aria-label={`Purge ${nameOf(i.id)}`}
                        onClick={() => confirm(`Permanently delete ${nameOf(i.id)}? This cannot be undone.`) && purge.mutate(nameOf(i.id))}>Purge</Button>
                    </> : <Button size="small" appearance="subtle" icon={<Trash2 />} aria-label={`Delete ${nameOf(i.id)}`}
                      onClick={e => { e.stopPropagation(); if (confirm(`Delete ${nameOf(i.id)}? It can be recovered from the deleted list.`)) del.mutate(nameOf(i.id)) }} />}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          {list.data?.length === 0 && <div style={{ padding: 12 }}><Text>{deleted ? `No deleted ${kind}.` : `No ${kind} yet.`}</Text></div>}
        </Card>
        {sel && !deleted && <Detail r={r} kind={kind} name={sel} />}
      </div>
      <Card style={{ flex: '0 0 320px', display: 'grid', gap: 8 }}>
        <Text weight="semibold">Generate / import {kind.slice(0, -1)}</Text>
        <Field label="Name" required><Input value={form.name} onChange={set('name')} placeholder="my-name" /></Field>
        {kind === 'secrets' && <>
          <Field label="Value" required><Textarea value={form.value} onChange={set('value')} rows={3} /></Field>
          <Field label="Content type"><Input value={form.contentType} onChange={set('contentType')} /></Field>
        </>}
        {kind === 'keys' && <>
          <Field label="Key type"><Select value={form.kty} onChange={(_, d) => setForm(f => ({ ...f, kty: d.value }))}><option>RSA</option><option>EC</option></Select></Field>
          {form.kty === 'RSA'
            ? <Field label="RSA key size"><Select value={form.size} onChange={(_, d) => setForm(f => ({ ...f, size: d.value }))}><option>2048</option><option>3072</option><option>4096</option></Select></Field>
            : <Field label="Curve"><Select value={form.crv} onChange={(_, d) => setForm(f => ({ ...f, crv: d.value }))}><option>P-256</option><option>P-384</option><option>P-521</option></Select></Field>}
        </>}
        {kind === 'certificates' && <>
          <Field label="Subject"><Input value={form.subject} onChange={set('subject')} /></Field>
          <Field label="Validity (months)"><Input type="number" value={form.months} onChange={set('months')} /></Field>
        </>}
        <Button appearance="primary" icon={<Plus />} disabled={!valid || create.isPending} onClick={() => create.mutate()}>Create</Button>
      </Card>
    </div>
  )
}

function Detail({ r, kind, name }: { r: Resource; kind: Kind; name: string }) {
  const qc = useQueryClient()
  const [reveal, setReveal] = useState(false)
  const [newValue, setNewValue] = useState('')
  const versions = useQuery({ queryKey: ['kv', r.id, kind, name, 'versions'], queryFn: () => listAll(r, `${kind}/${name}/versions`) })
  const current = useQuery({ queryKey: ['kv', r.id, kind, name, 'current'], queryFn: () => dataCall<any>(r, `${kind}/${name}`) })
  const curId: string | undefined = current.data?.id ?? current.data?.key?.kid
  const curAttrs: Item['attributes'] = current.data?.attributes ?? {}
  const [attrs, setAttrs] = useState({ enabled: true, nbf: '', exp: '' })
  useEffect(() => {
    setAttrs({ enabled: curAttrs.enabled !== false, nbf: toLocalInput(curAttrs.nbf), exp: toLocalInput(curAttrs.exp) })
  }, [current.data]) // eslint-disable-line react-hooks/exhaustive-deps
  const patch = useMutation({
    mutationFn: ({ version, attributes }: { version: string; attributes: Record<string, unknown> }) =>
      dataCall(r, `${kind}/${name}/${version}`, { method: 'PATCH', body: JSON.stringify({ attributes }) }),
    onSuccess: () => { qc.invalidateQueries({ queryKey: ['kv', r.id] }); notify('success', 'Properties updated') },
    onError: (e: Error) => notify('error', 'Update failed', e.message),
  })
  const addVersion = useMutation({
    mutationFn: () => dataCall(r, `secrets/${name}`, { method: 'PUT', body: JSON.stringify({ value: newValue }) }),
    onSuccess: () => { setNewValue(''); qc.invalidateQueries({ queryKey: ['kv', r.id] }); notify('success', 'New version created') },
    onError: (e: Error) => notify('error', 'Failed', e.message),
  })
  return (
    <Card style={{ display: 'grid', gap: 8 }}>
      <Text weight="semibold" size={400}>{name}</Text>
      {kind === 'secrets' && <>
        <div style={{ display: 'flex', gap: 8 }}>
          <Input readOnly type={reveal ? 'text' : 'password'} value={current.data?.value ?? ''} style={{ flex: 1, fontFamily: 'monospace' }} />
          <Button icon={<Eye />} onClick={() => setReveal(v => !v)}>{reveal ? 'Hide' : 'Show'}</Button>
        </div>
        <div style={{ display: 'flex', gap: 8 }}>
          <Input placeholder="New version value" value={newValue} onChange={(_, d) => setNewValue(d.value)} style={{ flex: 1 }} />
          <Button disabled={!newValue || addVersion.isPending} onClick={() => addVersion.mutate()}>New version</Button>
        </div>
      </>}
      {kind === 'keys' && current.data?.key && <pre style={{ fontSize: 12, maxHeight: 160, overflow: 'auto', margin: 0 }}>{JSON.stringify({ kty: current.data.key.kty, key_ops: current.data.key.key_ops, crv: current.data.key.crv, kid: current.data.key.kid }, null, 2)}</pre>}
      {kind === 'certificates' && current.data && <pre style={{ fontSize: 12, maxHeight: 160, overflow: 'auto', margin: 0 }}>{JSON.stringify({ id: current.data.id, x5t: current.data.x5t, subject: current.data.policy?.x509_props?.subject, attributes: current.data.attributes }, null, 2)}</pre>}
      {curId && (
        <div style={{ display: 'grid', gap: 6, gridTemplateColumns: 'repeat(auto-fit, minmax(190px, 1fr))', alignItems: 'end' }}>
          <Switch checked={attrs.enabled} onChange={(_, d) => setAttrs(a => ({ ...a, enabled: d.checked }))} label="Enabled" />
          <Field label="Activation date"><Input type="datetime-local" value={attrs.nbf} onChange={(_, d) => setAttrs(a => ({ ...a, nbf: d.value }))} /></Field>
          <Field label="Expiration date"><Input type="datetime-local" value={attrs.exp} onChange={(_, d) => setAttrs(a => ({ ...a, exp: d.value }))} /></Field>
          <Button appearance="primary" disabled={patch.isPending}
            onClick={() => patch.mutate({ version: versionOf(curId), attributes: { enabled: attrs.enabled, nbf: fromLocalInput(attrs.nbf), exp: fromLocalInput(attrs.exp) } })}>Save properties</Button>
        </div>
      )}
      <Text weight="semibold">Versions</Text>
      <Table size="small" aria-label="Versions">
        <TableHeader><TableRow><TableHeaderCell>Version</TableHeaderCell><TableHeaderCell>Created</TableHeaderCell><TableHeaderCell>Status</TableHeaderCell><TableHeaderCell /></TableRow></TableHeader>
        <TableBody>{(versions.data ?? []).map(v => (
          <TableRow key={v.id}><TableCell style={{ fontFamily: 'monospace' }}>{versionOf(v.id)}</TableCell><TableCell>{when(v.attributes.created)}</TableCell><TableCell>{statusOf(v.attributes).label}</TableCell>
            <TableCell><Button size="small" appearance="subtle" disabled={patch.isPending}
              onClick={() => patch.mutate({ version: versionOf(v.id), attributes: { enabled: v.attributes.enabled === false } })}>{v.attributes.enabled === false ? 'Enable' : 'Disable'}</Button></TableCell></TableRow>
        ))}</TableBody>
      </Table>
    </Card>
  )
}
