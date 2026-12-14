import { useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Badge, Button, Checkbox, Field, Input, MessageBar, MessageBarBody, Text } from '@fluentui/react-components'
import { ArrowDownload20Regular, ArrowUpload20Regular } from '@fluentui/react-icons'
import { api, apis } from '../api'
import { notify } from '../events'
import { Card, PageHeader } from '../ui'

interface Item { resource: string; status: string; message: string }

export function Environment() {
  const qc = useQueryClient()
  const groups = useQuery({ queryKey: ['groups'], queryFn: apis.groups })
  const [selected, setSelected] = useState<string[] | null>(null) // null = all
  const [withSecrets, setWithSecrets] = useState(false)
  const [passphrase, setPassphrase] = useState('')
  const [doc, setDoc] = useState<any>(null)
  const [fileName, setFileName] = useState('')
  const [impPass, setImpPass] = useState('')
  const [report, setReport] = useState<{ items: Item[]; dryRun: boolean } | null>(null)
  const file = useRef<HTMLInputElement>(null)

  const exp = useMutation({
    mutationFn: async () => {
      const res = await fetch('/api/environment/export', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ groups: selected ?? undefined, includeSecrets: withSecrets, passphrase: withSecrets ? passphrase : undefined }),
      })
      const text = await res.text()
      if (!res.ok) throw new Error(JSON.parse(text).error?.message ?? res.statusText)
      const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }))
      const a = document.createElement('a'); a.href = url; a.download = 'environment.localazure.json'; a.click(); URL.revokeObjectURL(url)
    },
    onSuccess: () => notify('success', 'Environment exported'),
    onError: (e: Error) => notify('error', 'Export failed', e.message),
  })
  const imp = useMutation({
    mutationFn: async (dryRun: boolean) => ({ ...(await api<{ items: Item[] }>('/api/environment/import', { method: 'POST', body: JSON.stringify({ environment: doc, passphrase: impPass || undefined, dryRun }) })), dryRun }),
    onSuccess: r => { setReport(r); if (!r.dryRun) { notify('info', 'Import started', 'Resources are being provisioned'); qc.invalidateQueries() } },
  })
  const encrypted = !!doc?.secrets
  const toggle = (g: string) => setSelected(s => { const cur = s ?? (groups.data ?? []).map(x => x.name); return cur.includes(g) ? cur.filter(x => x !== g) : [...cur, g] })
  const isSel = (g: string) => (selected ?? (groups.data ?? []).map(x => x.name)).includes(g)

  return (
    <>
      <PageHeader title="Environment" subtitle="Export your setup to a file so teammates can recreate the same resources and settings." />
      <div style={{ padding: '0 24px 24px', display: 'grid', gap: 16, maxWidth: 820 }}>
        <Card style={{ display: 'grid', gap: 10 }}>
          <Text weight="semibold" size={400}>Export</Text>
          <Text size={200}>Includes resource groups, resources and their creation settings. Ports and generated passwords are recreated on import unless you include secrets.</Text>
          <div>{(groups.data ?? []).map(g => <Checkbox key={g.name} label={g.name} checked={isSel(g.name)} onChange={() => toggle(g.name)} />)}</div>
          <Checkbox checked={withSecrets} onChange={(_, d) => setWithSecrets(!!d.checked)} label="Include secrets (keys and passwords), encrypted with a passphrase" />
          {withSecrets && <Field label="Passphrase (min. 8 characters; share it separately from the file)">
            <Input type="password" value={passphrase} onChange={(_, d) => setPassphrase(d.value)} /></Field>}
          <div><Button appearance="primary" icon={<ArrowDownload20Regular />} disabled={exp.isPending || (withSecrets && passphrase.length < 8)} onClick={() => exp.mutate()}>Export to file</Button></div>
        </Card>
        <Card style={{ display: 'grid', gap: 10 }}>
          <Text weight="semibold" size={400}>Import</Text>
          <input ref={file} type="file" accept=".json,application/json" hidden onChange={async e => {
            const f = e.target.files?.[0]; if (!f) return
            try { setDoc(JSON.parse(await f.text())); setFileName(f.name); setReport(null) } catch { notify('error', 'Not a valid JSON file') }
            e.target.value = ''
          }} />
          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
            <Button icon={<ArrowUpload20Regular />} onClick={() => file.current?.click()}>Choose file…</Button>
            <Text>{fileName || 'No file selected'}</Text>
          </div>
          {doc && <Text size={200}>{(doc.resourceGroups ?? []).length} resource groups, {(doc.resources ?? []).length} resources{encrypted ? ', encrypted secrets' : ''}.</Text>}
          {encrypted && <Field label="Passphrase"><Input type="password" value={impPass} onChange={(_, d) => setImpPass(d.value)} /></Field>}
          <div style={{ display: 'flex', gap: 8 }}>
            <Button disabled={!doc || imp.isPending} onClick={() => imp.mutate(true)}>Preview</Button>
            <Button appearance="primary" disabled={!doc || imp.isPending} onClick={() => imp.mutate(false)}>Import</Button>
          </div>
          {imp.error && <MessageBar intent="error"><MessageBarBody>{(imp.error as Error).message}</MessageBarBody></MessageBar>}
          {report && <div style={{ display: 'grid', gap: 4 }}>
            <Text weight="semibold">{report.dryRun ? 'Preview (nothing changed)' : 'Result'}</Text>
            {report.items.map((i, k) => (
              <div key={k} style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                <Badge appearance="tint" color={i.status.includes('create') ? 'success' : i.status === 'failed' ? 'danger' : 'subtle'}>{i.status}</Badge>
                <Text>{i.resource}</Text><Text size={200}>{i.message}</Text>
              </div>))}
          </div>}
        </Card>
      </div>
    </>
  )
}
