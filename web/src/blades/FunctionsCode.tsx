import { useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button, Checkbox, MessageBar, MessageBarBody, Text, Textarea } from '@fluentui/react-components'
import { FilePlus, Save, Upload } from 'lucide-react'
import { dataCall, ApiError, type Resource } from '../api'
import { notify } from '../events'
import { Card, Loading } from '../ui'

interface F { path: string; size: number }

const TEMPLATES: Record<string, (name: string) => Record<string, string>> = {
  node: n => ({
    'host.json': '{\n  "version": "2.0"\n}\n',
    [`${n}/function.json`]: JSON.stringify({ bindings: [{ authLevel: 'anonymous', type: 'httpTrigger', direction: 'in', name: 'req', methods: ['get', 'post'], route: n }, { type: 'http', direction: 'out', name: 'res' }] }, null, 2) + '\n',
    [`${n}/index.js`]: `module.exports = async function (context, req) {\n  context.log('${n} invoked');\n  context.res = { body: 'Hello, ' + (req.query.name || 'world') };\n};\n`,
  }),
  python: n => ({
    'host.json': '{\n  "version": "2.0"\n}\n',
    [`${n}/function.json`]: JSON.stringify({ scriptFile: '__init__.py', bindings: [{ authLevel: 'anonymous', type: 'httpTrigger', direction: 'in', name: 'req', methods: ['get', 'post'], route: n }, { type: 'http', direction: 'out', name: '$return' }] }, null, 2) + '\n',
    [`${n}/__init__.py`]: `import azure.functions as func\nimport logging\n\n\ndef main(req: func.HttpRequest) -> func.HttpResponse:\n    logging.info('${n} invoked')\n    return func.HttpResponse('Hello, ' + req.params.get('name', 'world'))\n`,
  }),
}

async function put(r: Resource, path: string, content: string, restart: boolean) {
  const res = await fetch(`${r.id}/data/file?path=${encodeURIComponent(path)}&restart=${restart}`, { method: 'PUT', headers: { 'Content-Type': 'text/plain' }, body: content })
  if (!res.ok) { const j = await res.json().catch(() => ({})); throw new ApiError(res.status, j.error?.code, j.error?.message ?? res.statusText) }
}

export default function FunctionsCode({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const files = useQuery({ queryKey: ['fn-files', r.id], queryFn: () => dataCall<F[]>(r, 'files') })
  const [path, setPath] = useState<string | null>(null)
  const [text, setText] = useState('')
  const [dirty, setDirty] = useState(false)
  const [restart, setRestart] = useState(true)
  const zip = useRef<HTMLInputElement>(null)
  const runtime = String(r.properties.runtime ?? 'node')

  const open = async (p: string) => {
    if (dirty && !confirm('Discard unsaved changes?')) return
    try { setText(await dataCall<string>(r, `file?path=${encodeURIComponent(p)}`)); setPath(p); setDirty(false) }
    catch (e) { notify('error', 'Could not open file', (e as Error).message) }
  }
  const save = useMutation({
    mutationFn: () => put(r, path!, text, restart),
    onSuccess: () => { setDirty(false); notify('success', 'Saved', path!); qc.invalidateQueries({ queryKey: ['fn-files', r.id] }); qc.invalidateQueries({ queryKey: ['fn-list', r.id] }) },
    onError: (e: Error) => notify('error', 'Save failed', e.message),
  })
  const addTemplate = useMutation({
    mutationFn: async (name: string) => {
      const t = TEMPLATES[runtime]; if (!t) throw new Error(`No template for ${runtime}; upload a zip instead.`)
      const entries = Object.entries(t(name)).filter(([p]) => p !== 'host.json' || !files.data?.some(f => f.path === 'host.json'))
      for (const [i, [p, c]] of entries.entries()) await put(r, p, c, i === entries.length - 1)
    },
    onSuccess: (_, n) => { notify('success', `Function ${n} added`); qc.invalidateQueries({ queryKey: ['fn-files', r.id] }); qc.invalidateQueries({ queryKey: ['fn-list', r.id] }) },
    onError: (e: Error) => notify('error', 'Could not add function', e.message),
  })
  const deploy = useMutation({
    mutationFn: async (file: File) => {
      const res = await fetch(`${r.id}/data/deploy`, { method: 'POST', headers: { 'Content-Type': 'application/zip' }, body: file })
      const j = await res.json().catch(() => ({}))
      if (!res.ok) throw new ApiError(res.status, j.error?.code, j.error?.message ?? res.statusText)
      return j as { files: number }
    },
    onSuccess: j => { notify('success', 'Deployed', `${j.files} files extracted`); qc.invalidateQueries({ queryKey: ['fn-files', r.id] }); qc.invalidateQueries({ queryKey: ['fn-list', r.id] }) },
    onError: (e: Error) => notify('error', 'Deploy failed', e.message),
  })
  const newFn = () => { const n = prompt('Name for the new HTTP-triggered function (letters, digits, - and _):', 'hello'); if (n && /^[A-Za-z][\w-]*$/.test(n)) addTemplate.mutate(n); else if (n) notify('error', 'Invalid function name') }

  if (files.isLoading) return <Loading />
  return (
    <div style={{ display: 'grid', gap: 12 }}>
      <Card style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
        <Button icon={<FilePlus />} onClick={newFn} disabled={addTemplate.isPending || !TEMPLATES[runtime]}>New HTTP function</Button>
        <input ref={zip} type="file" accept=".zip" hidden onChange={e => { const f = e.target.files?.[0]; if (f) deploy.mutate(f); e.target.value = '' }} />
        <Button icon={<Upload />} onClick={() => zip.current?.click()} disabled={deploy.isPending}>{deploy.isPending ? 'Deploying…' : 'Deploy zip'}</Button>
        <Text size={200}>The zip is extracted over /home/site/wwwroot (existing files with the same path are replaced). Works while the app is stopped.</Text>
      </Card>
      <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start', flexWrap: 'wrap' }}>
        <Card style={{ width: 260, flexShrink: 0, padding: 8, display: 'grid', gap: 2 }}>
          <Text weight="semibold">Files</Text>
          {(files.data ?? []).map(f => (
            <div key={f.path} onClick={() => open(f.path)} style={{ cursor: 'pointer', padding: '2px 4px', fontWeight: f.path === path ? 600 : 400, overflowWrap: 'anywhere', fontSize: 13 }}>{f.path}</div>
          ))}
          {files.data?.length === 0 && <Text size={200}>Empty. Add a function or deploy a zip.</Text>}
          <Text size={100}>node_modules, bin and obj are hidden.</Text>
        </Card>
        <Card style={{ flex: '1 1 480px', display: 'grid', gap: 8, minWidth: 0 }}>
          {path ? <>
            <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
              <Text weight="semibold" style={{ flex: 1 }}>{path}{dirty ? ' *' : ''}</Text>
              <Checkbox label="Restart host on save" checked={restart} onChange={(_, d) => setRestart(!!d.checked)} />
              <Button appearance="primary" icon={<Save />} disabled={!dirty || save.isPending} onClick={() => save.mutate()}>Save</Button>
            </div>
            <Textarea value={text} onChange={(_, d) => { setText(d.value); setDirty(true) }} rows={22} resize="vertical" spellCheck={false} style={{ width: '100%', fontFamily: 'Consolas, monospace' }} />
          </> : <MessageBar><MessageBarBody>Select a file to view or edit it.</MessageBarBody></MessageBar>}
        </Card>
      </div>
    </div>
  )
}
