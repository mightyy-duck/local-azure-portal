import { useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Button, Input, MessageBar, MessageBarBody, Text } from '@fluentui/react-components'
import { Plus, Save, Trash2 } from 'lucide-react'
import { api, type Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

export default function FunctionsConfig({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const initial = Object.entries((r.properties.appSettings ?? {}) as Record<string, string>)
  const [rows, setRows] = useState<[string, string][]>(initial)
  const [dirty, setDirty] = useState(false)
  const save = useMutation({
    mutationFn: () => api(`${r.id}/configure`, { method: 'POST', body: JSON.stringify({ appSettings: Object.fromEntries(rows.filter(([k]) => k.trim()).map(([k, v]) => [k.trim(), v])) }) }),
    onSuccess: () => { setDirty(false); notify('success', 'App settings saved', 'The app was restarted.'); qc.invalidateQueries({ queryKey: ['resource'] }); qc.invalidateQueries({ queryKey: ['fn-list', r.id] }) },
    onError: (e: Error) => notify('error', 'Could not save settings', e.message),
  })
  const set = (next: [string, string][]) => { setRows(next); setDirty(true) }
  return (
    <Card style={{ display: 'grid', gap: 8, maxWidth: 760 }}>
      <Text weight="semibold" size={400}>Application settings</Text>
      <MessageBar><MessageBarBody>
        Settings become environment variables of the Functions host. Saving restarts the app (code is kept). For timer, queue and blob triggers set
        <code> AzureWebJobsStorage </code> to a storage account's connection string using its <b>internal</b> address (the host runs in Docker, so <code>localhost</code> will not reach Azurite).
      </MessageBarBody></MessageBar>
      {rows.map(([k, v], i) => (
        <div key={i} style={{ display: 'flex', gap: 6 }}>
          <Input value={k} placeholder="NAME" style={{ width: 240 }} onChange={(_, d) => set(rows.map((x, j) => (j === i ? [d.value, x[1]] : x)))} />
          <Input value={v} placeholder="value" style={{ flex: 1 }} onChange={(_, d) => set(rows.map((x, j) => (j === i ? [x[0], d.value] : x)))} />
          <Button icon={<Trash2 />} aria-label="Remove setting" onClick={() => set(rows.filter((_, j) => j !== i))} />
        </div>
      ))}
      <div style={{ display: 'flex', gap: 8 }}>
        <Button icon={<Plus />} onClick={() => set([...rows, ['', '']])}>Add setting</Button>
        <Button appearance="primary" icon={<Save />} disabled={!dirty || save.isPending} onClick={() => save.mutate()}>{save.isPending ? 'Restarting…' : 'Save and restart'}</Button>
      </div>
    </Card>
  )
}
