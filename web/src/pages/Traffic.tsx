import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Badge, Button, Dropdown, Field, Input, MessageBar, MessageBarBody, Option, Slider, Switch, Text, tokens } from '@fluentui/react-components'
import { Copy } from 'lucide-react'
import { api } from '../api'
import { notify } from '../events'
import { Card, Loading, PageHeader, friendlyType } from '../ui'
import { ServiceIcon } from '../icons'

interface Profile {
  enabled: boolean; port: number; latencyMs: number; jitterMs: number; bandwidthKbps: number
  dropPct: number; errorPct: number; stallPct: number; cutPct: number; preset: string
}
interface Stats { connections: number; refused: number; errors: number; stalled: number; cut: number; bytesUp: number; bytesDown: number }
interface Row { id: string; name: string; type: string; shapeable: boolean; powerState?: string; profile: Profile; stats: Stats | null }

type Shape = Omit<Profile, 'enabled' | 'port' | 'preset'>
export const PRESETS: Record<string, Shape> = {
  'Healthy network': { latencyMs: 0, jitterMs: 0, bandwidthKbps: 0, dropPct: 0, errorPct: 0, stallPct: 0, cutPct: 0 },
  'Busy (slightly slow)': { latencyMs: 80, jitterMs: 60, bandwidthKbps: 0, dropPct: 0, errorPct: 1, stallPct: 0, cutPct: 0 },
  'Slow mobile (3G)': { latencyMs: 300, jitterMs: 200, bandwidthKbps: 780, dropPct: 1, errorPct: 2, stallPct: 0, cutPct: 1 },
  'Flaky': { latencyMs: 150, jitterMs: 400, bandwidthKbps: 2000, dropPct: 8, errorPct: 10, stallPct: 2, cutPct: 8 },
  'Jammed': { latencyMs: 1500, jitterMs: 2500, bandwidthKbps: 128, dropPct: 15, errorPct: 20, stallPct: 5, cutPct: 15 },
  'Outage': { latencyMs: 0, jitterMs: 0, bandwidthKbps: 0, dropPct: 100, errorPct: 0, stallPct: 0, cutPct: 0 },
}
export const clamp = (v: number, hi = 100) => Math.max(0, Math.min(hi, v))
/** Intensity 100 = the preset as defined; lower is calmer, higher is worse. */
export function scaled(base: Shape, pct: number): Shape {
  const k = pct / 100
  return {
    latencyMs: Math.round(base.latencyMs * k), jitterMs: Math.round(base.jitterMs * k),
    bandwidthKbps: base.bandwidthKbps ? Math.max(8, Math.round(base.bandwidthKbps / Math.max(k, 0.1))) : 0,
    dropPct: clamp(+(base.dropPct * k).toFixed(1)), errorPct: clamp(+(base.errorPct * k).toFixed(1)),
    stallPct: clamp(+(base.stallPct * k).toFixed(1)), cutPct: clamp(+(base.cutPct * k).toFixed(1)),
  }
}
export const kb = (n: number) => n > 1048576 ? `${(n / 1048576).toFixed(1)} MB` : n > 1024 ? `${(n / 1024).toFixed(1)} KB` : `${n} B`

/** One numeric setting: short label above, unit inside the box, so every field has the same height and width. */
function Num({ label, value, onChange, unit, max, hint }: { label: string; value: number; onChange: (v: number) => void; unit: string; max?: number; hint?: string }) {
  return (
    <Field label={label} hint={hint} style={{ minWidth: 0 }}>
      <Input type="number" min={0} max={max} value={String(value)} style={{ width: '100%', minWidth: 0 }} contentAfter={<Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>{unit}</Text>}
        onChange={(_, d) => onChange(Math.max(0, Number(d.value) || 0))} />
    </Field>
  )
}

function Service({ row }: { row: Row }) {
  const qc = useQueryClient()
  const [p, setP] = useState<Profile>(row.profile)
  const [intensity, setIntensity] = useState(100)
  const save = useMutation({
    mutationFn: (next: Profile) => api<Row>(`/api/traffic?id=${encodeURIComponent(row.id)}`, { method: 'PUT', body: JSON.stringify(next) }),
    onSuccess: r => { setP(r.profile); qc.invalidateQueries({ queryKey: ['traffic'] }) },
    onError: (e: Error) => notify('error', `Traffic shaper: ${row.name}`, e.message),
  })
  const apply = (next: Profile) => { setP(next); if (next.enabled) save.mutate(next) }
  const set = (patch: Partial<Profile>) => setP({ ...p, ...patch, preset: 'Custom' })
  const endpoint = `localhost:${p.port}`
  const s = row.stats
  return (
    <Card style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 16 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
        <ServiceIcon type={row.type} size={28} />
        <div style={{ minWidth: 160 }}>
          <Text weight="semibold" block>{row.name}</Text>
          <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>{friendlyType(row.type)} · {row.powerState ?? 'Unknown'}</Text>
        </div>
        <Switch label={p.enabled ? 'Shaping on' : 'Off'} checked={p.enabled} disabled={save.isPending}
          onChange={(_, d) => { const next = { ...p, enabled: d.checked }; setP(next); save.mutate(next) }} />
        {p.enabled && p.port > 0 && (
          <Badge appearance="tint" color="brand" size="large">connect via {endpoint}</Badge>
        )}
        {p.enabled && <Button size="small" appearance="subtle" icon={<Copy />} aria-label="Copy proxied endpoint"
          onClick={() => { navigator.clipboard?.writeText(endpoint); notify('info', 'Copied', endpoint) }} />}
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(240px, 1fr))', gap: 16, alignItems: 'start' }}>
        <Field label="Scenario">
          <Dropdown value={p.preset || 'Custom'} selectedOptions={[p.preset]}
            onOptionSelect={(_, d) => { const n = d.optionValue!; setIntensity(100); apply({ ...p, ...PRESETS[n], preset: n }) }}>
            {Object.keys(PRESETS).map(n => <Option key={n}>{n}</Option>)}
          </Dropdown>
        </Field>
        <Field label={`Intensity ${intensity}%`} hint="Scales the scenario: less is calmer, more is worse.">
          <Slider min={0} max={200} step={10} value={intensity} disabled={!PRESETS[p.preset]}
            onChange={(_, d) => { setIntensity(d.value); apply({ ...p, ...scaled(PRESETS[p.preset], d.value) }) }} />
        </Field>
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(170px, 1fr))', gap: 16, alignItems: 'start' }}>
        <Num label="Latency" unit="ms" value={p.latencyMs} onChange={v => set({ latencyMs: v })} max={60000} />
        <Num label="Jitter" unit="ms" value={p.jitterMs} onChange={v => set({ jitterMs: v })} max={60000} />
        <Num label="Bandwidth cap" unit="kbit/s" hint="0 means no cap" value={p.bandwidthKbps} onChange={v => set({ bandwidthKbps: v })} />
        <Num label="Refused" unit="% conns" value={p.dropPct} onChange={v => set({ dropPct: clamp(v) })} max={100} />
        <Num label="HTTP 503" unit="% conns" value={p.errorPct} onChange={v => set({ errorPct: clamp(v) })} max={100} />
        <Num label="Hang" unit="% conns" value={p.stallPct} onChange={v => set({ stallPct: clamp(v) })} max={100} />
        <Num label="Cut mid-way" unit="% conns" value={p.cutPct} onChange={v => set({ cutPct: clamp(v) })} max={100} />
      </div>
      <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
        <Button appearance="primary" disabled={!p.enabled || save.isPending} onClick={() => save.mutate(p)}>Apply changes</Button>
      </div>
      {s && (
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
          {s.connections} connections · {s.refused} refused · {s.errors} × 503 · {s.stalled} hung · {s.cut} cut · ↑ {kb(s.bytesUp)} ↓ {kb(s.bytesDown)}
        </Text>
      )}
    </Card>
  )
}

export function Traffic() {
  const q = useQuery({ queryKey: ['traffic'], queryFn: () => api<{ value: Row[] }>('/api/traffic').then(r => r.value), refetchInterval: 4000 })
  const rows = q.data?.filter(r => r.shapeable)
  return (
    <div>
      <PageHeader title="Traffic shaper" subtitle="Put a slow, jammed or flaky network in front of a service to test how your app copes" />
      <div style={{ padding: 16, display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12, maxWidth: 1100 }}>
        <MessageBar><MessageBarBody>
          Turn shaping on for a service, then point your app at the <b>proxied endpoint</b> (localhost:port) instead of the service's normal port.
          The proxy is one small in-process listener per shaped service and uses no memory when switched off. It starts a stopped service on the first connection.
          Failures are rolled per connection, so apps that keep connections open see them less often.
        </MessageBarBody></MessageBar>
        {!rows ? <Loading /> : rows.length === 0 ? <Text>No services to shape yet. Create a resource first.</Text> : rows.map(r => <Service key={r.id} row={r} />)}
      </div>
    </div>
  )
}
