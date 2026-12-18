import { useMemo, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Button, Dropdown, Input, Option, Text, tokens } from '@fluentui/react-components'
import { Download, Eraser, Pause, Play } from 'lucide-react'
import { apis, type Resource } from '../api'

/** Container stdout/stderr, polled while "Live". */
export default function WebAppLogStream({ resource: r }: { resource: Resource }) {
  const [live, setLive] = useState(true)
  const [filter, setFilter] = useState('')
  const [skip, setSkip] = useState(0)
  const q = useQuery({ queryKey: ['logstream', r.id.toLowerCase()], queryFn: () => apis.logs(r.id), refetchInterval: live ? 2000 : false, retry: false })
  const lines = useMemo(() => (q.data ?? '').split('\n').filter(Boolean), [q.data])
  const shown = lines.slice(skip).filter(l => l.toLowerCase().includes(filter.toLowerCase()))
  const download = () => {
    const url = URL.createObjectURL(new Blob([shown.join('\n')], { type: 'text/plain' }))
    Object.assign(document.createElement('a'), { href: url, download: `${r.name}-logs.txt` }).click()
    URL.revokeObjectURL(url)
  }
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 10 }}>
      <div style={{ display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
        <Dropdown value={live ? 'Live (streaming)' : 'Paused'} selectedOptions={[live ? 'live' : 'paused']} onOptionSelect={(_, d) => setLive(d.optionValue === 'live')} style={{ minWidth: 180 }} aria-label="Timeframe">
          <Option value="live" text="Live (streaming)">Live (streaming)</Option><Option value="paused" text="Paused">Paused</Option>
        </Dropdown>
        <Input placeholder="Search log messages…" value={filter} onChange={(_, d) => setFilter(d.value)} style={{ minWidth: 260 }} />
        <Button appearance="subtle" icon={live ? <Pause /> : <Play />} onClick={() => setLive(l => !l)}>{live ? 'Pause' : 'Resume'}</Button>
        <Button appearance="subtle" icon={<Eraser />} onClick={() => setSkip(lines.length)}>Clear</Button>
        <Button appearance="subtle" icon={<Download />} disabled={!shown.length} onClick={download}>Download</Button>
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Container: main</Text>
      </div>
      <pre aria-label="Log output" style={{ margin: 0, minHeight: 360, maxHeight: '60vh', overflow: 'auto', background: '#000', color: '#d4d4d4', padding: 12, fontSize: 12 }}>
        {shown.length ? shown.join('\n') : q.error ? (q.error as Error).message : 'Waiting for log entries…\nNew log entries will appear here as your app generates them.'}
      </pre>
    </div>
  )
}
