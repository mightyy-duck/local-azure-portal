import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Input, MessageBar, MessageBarBody, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, Textarea,
} from '@fluentui/react-components'
import { Add20Regular, Delete20Regular, Play20Regular, Save20Regular } from '@fluentui/react-icons'
import { dataCall, Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

type Doc = Record<string, any>
interface Coll { id: string; partitionKey: { paths: string[] } }
const J = { 'Content-Type': 'application/json' }

function pkOf(doc: Doc, path: string) {
  return path.replace(/^\//, '').split('/').reduce<any>((o, k) => (o == null ? o : o[k]), doc)
}

export default function CosmosExplorer({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const err = (e: unknown) => notify('error', 'Cosmos request failed', (e as Error).message)
  const [db, setDb] = useState<string>()
  const [coll, setColl] = useState<Coll>()
  const [newDb, setNewDb] = useState('')
  const [newColl, setNewColl] = useState('')
  const [newPk, setNewPk] = useState('/id')
  const [query, setQuery] = useState('SELECT * FROM c')
  const [items, setItems] = useState<Doc[]>([])
  const [cont, setCont] = useState<string | null>(null)
  const [editing, setEditing] = useState<string | null>(null) // JSON text of the doc being edited
  const [error, setError] = useState('')

  const dbs = useQuery({ queryKey: ['cdb', r.id], queryFn: () => dataCall<{ id: string }[]>(r, 'databases') })
  const colls = useQuery({ queryKey: ['ccoll', r.id, db], enabled: !!db, queryFn: () => dataCall<Coll[]>(r, `databases/${db}/containers`) })
  // open the first database automatically so containers are visible straight away
  if (!db && dbs.data?.length) setTimeout(() => setDb(dbs.data![0].id), 0)
  const base = db && coll ? `databases/${db}/containers/${coll.id}` : ''

  const runQuery = useMutation({
    mutationFn: (c: string | null) => dataCall<{ items: Doc[]; continuation: string | null }>(r, `${base}/query`, { method: 'POST', headers: J, body: JSON.stringify({ query, continuation: c }) }),
    onSuccess: (res, c) => { setItems(p => (c ? [...p, ...res.items] : res.items)); setCont(res.continuation); setError('') },
    onError: (e: Error) => setError(e.message),
  })
  const createDb = useMutation({
    mutationFn: () => dataCall(r, 'databases', { method: 'POST', headers: J, body: JSON.stringify({ id: newDb }) }),
    onSuccess: () => { setNewDb(''); qc.invalidateQueries({ queryKey: ['cdb', r.id] }) }, onError: err,
  })
  const delDb = useMutation({
    mutationFn: (d: string) => dataCall(r, `databases/${d}`, { method: 'DELETE' }),
    onSuccess: () => { setDb(undefined); setColl(undefined); setItems([]); qc.invalidateQueries({ queryKey: ['cdb', r.id] }) }, onError: err,
  })
  const createColl = useMutation({
    mutationFn: () => dataCall(r, `databases/${db}/containers`, { method: 'POST', headers: J, body: JSON.stringify({ id: newColl, partitionKeyPath: newPk }) }),
    onSuccess: () => { setNewColl(''); qc.invalidateQueries({ queryKey: ['ccoll', r.id] }) }, onError: err,
  })
  const delColl = useMutation({
    mutationFn: (c: string) => dataCall(r, `databases/${db}/containers/${c}`, { method: 'DELETE' }),
    onSuccess: () => { setColl(undefined); setItems([]); qc.invalidateQueries({ queryKey: ['ccoll', r.id] }) }, onError: err,
  })
  const save = useMutation({
    mutationFn: () => dataCall(r, `${base}/items`, { method: 'POST', headers: J, body: editing! }),
    onSuccess: () => { notify('success', 'Item saved'); setEditing(null); runQuery.mutate(null) },
    onError: (e: Error) => notify('error', 'Save failed', e.message),
  })
  const delItem = useMutation({
    mutationFn: (d: Doc) => dataCall(r, `${base}/items?id=${encodeURIComponent(d.id)}&pk=${encodeURIComponent(JSON.stringify(pkOf(d, coll!.partitionKey.paths[0]) ?? null))}`, { method: 'DELETE' }),
    onSuccess: () => runQuery.mutate(null), onError: err,
  })

  const pickColl = (c: Coll) => { setColl(c); setItems([]); setCont(null); setEditing(null); setTimeout(() => runQuery.mutate(null), 0) }
  let editError = ''
  if (editing) { try { JSON.parse(editing) } catch (e) { editError = (e as Error).message } }

  return (
    <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start', flexWrap: 'wrap' }}>
      <Card style={{ width: 280, flexShrink: 0, padding: 8, display: 'grid', gap: 6 }}>
        <Text weight="semibold">Data</Text>
        <form onSubmit={e => { e.preventDefault(); if (newDb) createDb.mutate() }} style={{ display: 'flex', gap: 4 }}>
          <Input size="small" value={newDb} onChange={(_, d) => setNewDb(d.value)} placeholder="new database id" style={{ flex: 1 }} />
          <Button size="small" icon={<Add20Regular />} type="submit" aria-label="Create database" />
        </form>
        {(dbs.data ?? []).map(d => (
          <div key={d.id}>
            <div onClick={() => { setDb(d.id); setColl(undefined); setItems([]) }} style={{ display: 'flex', justifyContent: 'space-between', cursor: 'pointer', fontWeight: db === d.id ? 600 : 400 }}>
              <span>{db === d.id ? '▾' : '▸'} {d.id}</span>
              <Button size="small" appearance="subtle" icon={<Delete20Regular />} aria-label={`Delete database ${d.id}`}
                onClick={e => { e.stopPropagation(); if (confirm(`Delete database ${d.id}?`)) delDb.mutate(d.id) }} />
            </div>
            {db === d.id && <div style={{ paddingLeft: 14, display: 'grid', gap: 4 }}>
              {(colls.data ?? []).map(c => (
                <div key={c.id} onClick={() => pickColl(c)} style={{ display: 'flex', justifyContent: 'space-between', cursor: 'pointer', fontWeight: coll?.id === c.id ? 600 : 400 }}>
                  <span>{c.id} <Text size={100}>{c.partitionKey.paths[0]}</Text></span>
                  <Button size="small" appearance="subtle" icon={<Delete20Regular />} aria-label={`Delete container ${c.id}`}
                    onClick={e => { e.stopPropagation(); if (confirm(`Delete container ${c.id}?`)) delColl.mutate(c.id) }} />
                </div>
              ))}
              <form onSubmit={e => { e.preventDefault(); if (newColl) createColl.mutate() }} style={{ display: 'flex', gap: 4 }}>
                <Input size="small" value={newColl} onChange={(_, x) => setNewColl(x.value)} placeholder="container id" style={{ flex: 1 }} />
                <Input size="small" value={newPk} onChange={(_, x) => setNewPk(x.value)} placeholder="/pk" style={{ width: 70 }} />
                <Button size="small" icon={<Add20Regular />} type="submit" aria-label="Create container" />
              </form>
            </div>}
          </div>
        ))}
      </Card>
      <div style={{ flex: '1 1 480px', display: 'grid', gap: 8, minWidth: 0 }}>
        {!coll && <Text>Select a container, or create a database and container on the left.</Text>}
        {coll && <>
          <Card style={{ display: 'grid', gap: 8 }}>
            <Text weight="semibold">{db} / {coll.id}</Text>
            <Textarea value={query} onChange={(_, d) => setQuery(d.value)} rows={3} spellCheck={false} style={{ width: '100%', fontFamily: 'Consolas, monospace' }}
              onKeyDown={e => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); runQuery.mutate(null) } }} />
            <div style={{ display: 'flex', gap: 8 }}>
              <Button appearance="primary" icon={<Play20Regular />} disabled={runQuery.isPending} onClick={() => runQuery.mutate(null)}>Execute query</Button>
              <Button icon={<Add20Regular />} onClick={() => setEditing(JSON.stringify({ id: crypto.randomUUID(), [coll.partitionKey.paths[0].slice(1).split('/')[0]]: '' }, null, 2))}>New item</Button>
            </div>
          </Card>
          {error && <MessageBar intent="error"><MessageBarBody>{error}</MessageBarBody></MessageBar>}
          {editing !== null && <Card style={{ display: 'grid', gap: 8 }}>
            <Textarea value={editing} onChange={(_, d) => setEditing(d.value)} rows={12} spellCheck={false} style={{ width: '100%', fontFamily: 'Consolas, monospace' }} />
            {editError && <Text size={200} style={{ color: 'crimson' }}>{editError}</Text>}
            <div style={{ display: 'flex', gap: 8 }}>
              <Button appearance="primary" icon={<Save20Regular />} disabled={!!editError || save.isPending} onClick={() => save.mutate()}>Save (upsert)</Button>
              <Button onClick={() => setEditing(null)}>Cancel</Button>
            </div>
          </Card>}
          <Card style={{ padding: 0, overflow: 'auto', maxHeight: 460 }}>
            <Table size="small" aria-label="Items">
              <TableHeader><TableRow><TableHeaderCell>id</TableHeaderCell><TableHeaderCell>{coll.partitionKey.paths[0]}</TableHeaderCell><TableHeaderCell>Document</TableHeaderCell><TableHeaderCell /></TableRow></TableHeader>
              <TableBody>{items.map((d, i) => (
                <TableRow key={i} onClick={() => setEditing(JSON.stringify(Object.fromEntries(Object.entries(d).filter(([k]) => !k.startsWith('_'))), null, 2))} style={{ cursor: 'pointer' }}>
                  <TableCell>{String(d.id ?? '')}</TableCell>
                  <TableCell>{String(pkOf(d, coll.partitionKey.paths[0]) ?? '')}</TableCell>
                  <TableCell><code style={{ fontSize: 11 }}>{JSON.stringify(d).slice(0, 140)}</code></TableCell>
                  <TableCell><Button size="small" appearance="subtle" icon={<Delete20Regular />} aria-label={`Delete item ${d.id}`}
                    onClick={e => { e.stopPropagation(); if (d.id && confirm(`Delete item ${d.id}?`)) delItem.mutate(d) }} /></TableCell>
                </TableRow>))}
              </TableBody>
            </Table>
            {items.length === 0 && !runQuery.isPending && <div style={{ padding: 12 }}><Text>No results.</Text></div>}
            {cont && <div style={{ padding: 8 }}><Button size="small" onClick={() => runQuery.mutate(cont)}>Load more</Button></div>}
          </Card>
        </>}
      </div>
    </div>
  )
}
