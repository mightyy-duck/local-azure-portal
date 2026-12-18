import { useState } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Button, Input, MessageBar, MessageBarBody, Tab, TabList, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, Textarea, tokens } from '@fluentui/react-components'
import { Eye, EyeOff, Pencil, Plus, RefreshCw, Trash2 } from 'lucide-react'
import { api, type Resource } from '../api'
import { notify } from '../events'

type Row = { name: string; value: string; reveal?: boolean }
const toRows = (o: Record<string, string> | undefined): Row[] => Object.entries(o ?? {}).map(([name, value]) => ({ name, value: String(value) }))
const NAME_OK = /^[A-Za-z0-9_:.-]+$/
const mono = { fontFamily: 'ui-monospace, Consolas, monospace' }

/** App settings become environment variables of the container (like App Service). Applying restarts the app. */
export default function WebAppEnv({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const saved = toRows(r.properties.appSettings as Record<string, string> | undefined)
  const [tab, setTab] = useState('settings')
  const [rows, setRows] = useState<Row[]>(saved)
  const [showAll, setShowAll] = useState(false)
  const [advanced, setAdvanced] = useState(false)
  const [json, setJson] = useState('')
  const [filter, setFilter] = useState('')
  const filled = rows.filter(x => x.name.trim() !== '') // blank rows are ignored
  const dirty = JSON.stringify(filled.map(x => ({ name: x.name.trim(), value: x.value }))) !== JSON.stringify(saved)
  const names = filled.map(x => x.name.trim())
  const invalid = names.some(n => !NAME_OK.test(n)) || new Set(names).size !== names.length
  const save = useMutation({
    mutationFn: (next: Row[]) => api(`${r.id}/configure`, { method: 'POST', body: JSON.stringify({ appSettings: Object.fromEntries(next.map(x => [x.name.trim(), x.value])) }) }),
    onSuccess: () => { notify('success', 'Environment variables saved', 'The app was restarted with the new settings.'); qc.invalidateQueries({ queryKey: ['resource'] }) },
    onError: (e: Error) => notify('error', 'Could not save environment variables', e.message),
  })
  const reset = () => { setRows(saved); setAdvanced(false) }
  const openAdvanced = () => { setJson(JSON.stringify(rows.map(x => ({ name: x.name, value: x.value })), null, 2)); setAdvanced(true) }
  const applyAdvanced = () => {
    try {
      const v = JSON.parse(json)
      if (!Array.isArray(v) || v.some(x => typeof x?.name !== 'string')) throw new Error('Expected a list of { "name", "value" } objects')
      setRows(v.map((x: { name: string; value?: unknown }) => ({ name: x.name, value: String(x.value ?? '') })))
      setAdvanced(false)
    } catch (e) { notify('error', 'Invalid JSON', (e as Error).message) }
  }
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12 }}>
      <TabList selectedValue={tab} onTabSelect={(_, d) => setTab(String(d.value))}>
        <Tab value="settings">App settings</Tab><Tab value="conn">Connection strings</Tab>
      </TabList>
      {tab === 'conn' ? (
        <MessageBar><MessageBarBody>Connection strings are not simulated separately: add them as app settings (for example <code>SQLCONNSTR_main</code>) and they reach the container as environment variables.</MessageBarBody></MessageBar>
      ) : (
        <>
          <div style={{ display: 'flex', gap: 6, alignItems: 'center', flexWrap: 'wrap' }}>
            <Input placeholder="Search" value={filter} onChange={(_, d) => setFilter(d.value)} style={{ width: 220 }} />
            <Button appearance="subtle" icon={<Plus />} onClick={() => setRows([...rows, { name: '', value: '', reveal: true }])}>Add</Button>
            <Button appearance="subtle" icon={<RefreshCw />} onClick={() => { qc.invalidateQueries({ queryKey: ['resource'] }); reset() }}>Refresh</Button>
            <Button appearance="subtle" icon={showAll ? <EyeOff /> : <Eye />} onClick={() => setShowAll(s => !s)}>{showAll ? 'Hide values' : 'Show values'}</Button>
            <Button appearance="subtle" icon={<Pencil />} onClick={openAdvanced}>Advanced edit</Button>
          </div>
          <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>WEBSITES_PORT and PORT are set for you from the app port (Deployment Center).</Text>
          {advanced ? (
            <div style={{ display: 'grid', gap: 8 }}>
              <Textarea value={json} onChange={(_, d) => setJson(d.value)} rows={14} style={mono} resize="vertical" />
              <div style={{ display: 'flex', gap: 8 }}><Button appearance="primary" onClick={applyAdvanced}>OK</Button><Button onClick={() => setAdvanced(false)}>Cancel</Button></div>
            </div>
          ) : (
            <Table aria-label="App settings">
              <TableHeader><TableRow>
                <TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Value</TableHeaderCell><TableHeaderCell>Source</TableHeaderCell><TableHeaderCell style={{ width: 60 }}>Delete</TableHeaderCell>
              </TableRow></TableHeader>
              <TableBody>
                {rows.map((x, i) => !x.name.toLowerCase().includes(filter.toLowerCase()) ? null : (
                  <TableRow key={i}>
                    <TableCell><Input value={x.name} style={mono} aria-label="Name" onChange={(_, d) => setRows(rows.map((y, j) => (j === i ? { ...y, name: d.value } : y)))}
                      {...(x.name && !NAME_OK.test(x.name.trim()) ? { 'aria-invalid': true } : {})} /></TableCell>
                    <TableCell>
                      {showAll || x.reveal ? (
                        <Input value={x.value} style={{ ...mono, width: '100%' }} aria-label="Value" onChange={(_, d) => setRows(rows.map((y, j) => (j === i ? { ...y, value: d.value } : y)))} />
                      ) : (
                        <Button appearance="transparent" icon={<Eye />} onClick={() => setRows(rows.map((y, j) => (j === i ? { ...y, reveal: true } : y)))}>Show value</Button>
                      )}
                    </TableCell>
                    <TableCell>App Service</TableCell>
                    <TableCell><Button appearance="subtle" icon={<Trash2 />} aria-label={`Delete ${x.name || 'setting'}`} onClick={() => setRows(rows.filter((_, j) => j !== i))} /></TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
          {rows.length === 0 && !advanced && <Text>No app settings yet. Use Add to create one.</Text>}
          {invalid && <MessageBar intent="warning"><MessageBarBody>Names must be unique and use letters, digits, <code>_ : . -</code>.</MessageBarBody></MessageBar>}
          <div style={{ display: 'flex', gap: 8, borderTop: `1px solid ${tokens.colorNeutralStroke2}`, paddingTop: 12 }}>
            <Button appearance="primary" disabled={!dirty || invalid || save.isPending} onClick={() => save.mutate(filled)}>{save.isPending ? 'Applying…' : 'Apply'}</Button>
            <Button disabled={!dirty} onClick={reset}>Discard</Button>
          </div>
        </>
      )}
    </div>
  )
}
