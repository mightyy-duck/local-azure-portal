import { useState } from 'react'
import { Badge, Button, Input, Text } from '@fluentui/react-components'
import { Pencil, Plus, Trash2 } from 'lucide-react'

/** Shows tags as badges; "Edit" turns them into name/value rows. `onSave` receives the new map. */
export function TagsEditor({ tags, onSave, saving }: { tags: Record<string, string>; onSave: (t: Record<string, string>) => void; saving?: boolean }) {
  const [rows, setRows] = useState<[string, string][] | null>(null)
  if (!rows) {
    const e = Object.entries(tags)
    return (
      <span style={{ display: 'inline-flex', gap: 6, alignItems: 'center', flexWrap: 'wrap' }}>
        {e.length === 0 && <Text>—</Text>}
        {e.map(([k, v]) => <Badge key={k} appearance="tint">{k}: {v}</Badge>)}
        <Button size="small" appearance="subtle" icon={<Pencil />} onClick={() => setRows(e.length ? e : [['', '']])}>Edit</Button>
      </span>
    )
  }
  const dup = new Set(rows.map(r => r[0]).filter(Boolean)).size !== rows.filter(r => r[0]).length
  return (
    <div style={{ display: 'grid', gap: 6, maxWidth: 520 }}>
      {rows.map(([k, v], i) => (
        <div key={i} style={{ display: 'flex', gap: 6 }}>
          <Input size="small" placeholder="name" value={k} onChange={(_, d) => setRows(rows.map((r, j) => (j === i ? [d.value, r[1]] : r)))} />
          <Input size="small" style={{ flex: 1 }} placeholder="value" value={v} onChange={(_, d) => setRows(rows.map((r, j) => (j === i ? [r[0], d.value] : r)))} />
          <Button size="small" icon={<Trash2 />} aria-label="Remove tag" onClick={() => setRows(rows.filter((_, j) => j !== i))} />
        </div>
      ))}
      {dup && <Text size={200} style={{ color: 'crimson' }}>Tag names must be unique.</Text>}
      <div style={{ display: 'flex', gap: 6 }}>
        <Button size="small" icon={<Plus />} onClick={() => setRows([...rows, ['', '']])}>Add tag</Button>
        <Button size="small" appearance="primary" disabled={dup || saving} onClick={() => { onSave(Object.fromEntries(rows.filter(r => r[0].trim()).map(([k, v]) => [k.trim(), v]))); setRows(null) }}>Save</Button>
        <Button size="small" onClick={() => setRows(null)}>Cancel</Button>
      </div>
    </div>
  )
}
