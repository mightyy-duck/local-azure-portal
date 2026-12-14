import { useRef, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Input, MessageBar, MessageBarBody, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, Textarea, Select,
} from '@fluentui/react-components'
import { Add20Regular, Delete20Regular, Play20Regular } from '@fluentui/react-icons'
import { dataCall, Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

interface ResultSet { columns: string[]; rows: unknown[][]; truncated: boolean }
interface QueryResult { resultSets: ResultSet[]; elapsedMs: number }

export default function SqlEditor({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const [db, setDb] = useState('master')
  const [sql, setSql] = useState('SELECT name, state_desc FROM sys.databases;')
  const [newDb, setNewDb] = useState('')
  const [result, setResult] = useState<QueryResult | null>(null)
  const [error, setError] = useState('')
  const area = useRef<HTMLTextAreaElement>(null)

  const dbs = useQuery({ queryKey: ['sqldbs', r.id], queryFn: () => dataCall<ResultSet>(r, 'databases') })
  const objects = useQuery({ queryKey: ['sqlobjs', r.id, db], queryFn: () => dataCall<ResultSet>(r, `databases/${encodeURIComponent(db)}/objects`) })
  const dbNames = (dbs.data?.rows ?? []).map(x => String(x[0]))

  const run = useMutation({
    mutationFn: () => {
      // run the selection if any, else the whole editor
      const el = area.current
      const sel = el && el.selectionStart !== el.selectionEnd ? sql.slice(el.selectionStart, el.selectionEnd) : sql
      return dataCall<QueryResult>(r, 'query', { method: 'POST', body: JSON.stringify({ database: db, sql: sel }), headers: { 'Content-Type': 'application/json' } })
    },
    onSuccess: res => { setResult(res); setError(''); qc.invalidateQueries({ queryKey: ['sqlobjs', r.id] }); qc.invalidateQueries({ queryKey: ['sqldbs', r.id] }) },
    onError: (e: Error) => { setError(e.message); setResult(null) },
  })
  const create = useMutation({
    mutationFn: () => dataCall(r, 'databases', { method: 'POST', body: JSON.stringify({ name: newDb }), headers: { 'Content-Type': 'application/json' } }),
    onSuccess: () => { notify('success', `Database ${newDb} created`); setNewDb(''); qc.invalidateQueries({ queryKey: ['sqldbs', r.id] }) },
    onError: (e: Error) => notify('error', 'Create database failed', e.message),
  })
  const drop = useMutation({
    mutationFn: (n: string) => dataCall(r, `databases/${encodeURIComponent(n)}`, { method: 'DELETE' }),
    onSuccess: () => { setDb('master'); qc.invalidateQueries({ queryKey: ['sqldbs', r.id] }) },
    onError: (e: Error) => notify('error', 'Drop database failed', e.message),
  })

  // group object rows: schema, table, type, column, dtype, nullable
  const tables = new Map<string, { type: string; cols: string[] }>()
  for (const row of objects.data?.rows ?? []) {
    const key = `${row[0]}.${row[1]}`
    if (!tables.has(key)) tables.set(key, { type: String(row[2]), cols: [] })
    if (row[3]) tables.get(key)!.cols.push(`${row[3]} (${row[4]})`)
  }
  const system = ['master', 'tempdb', 'model', 'msdb']

  return (
    <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start', flexWrap: 'wrap' }}>
      <Card style={{ width: 260, flexShrink: 0, padding: 8, display: 'grid', gap: 8 }}>
        <Text weight="semibold">Databases</Text>
        <form onSubmit={e => { e.preventDefault(); if (newDb) create.mutate() }} style={{ display: 'flex', gap: 4 }}>
          <Input size="small" value={newDb} onChange={(_, d) => setNewDb(d.value)} placeholder="new database" style={{ flex: 1 }} />
          <Button size="small" icon={<Add20Regular />} type="submit" aria-label="Create database" />
        </form>
        {dbNames.map(n => (
          <div key={n} onClick={() => setDb(n)} style={{ display: 'flex', justifyContent: 'space-between', cursor: 'pointer', padding: '2px 4px', fontWeight: n === db ? 600 : 400 }}>
            <span>{n}</span>
            {!system.includes(n) && <Button size="small" appearance="subtle" icon={<Delete20Regular />} aria-label={`Drop ${n}`}
              onClick={e => { e.stopPropagation(); if (confirm(`Drop database ${n}? This deletes its data.`)) drop.mutate(n) }} />}
          </div>
        ))}
        <Text weight="semibold">Objects in {db}</Text>
        {[...tables.entries()].map(([name, t]) => (
          <details key={name}><summary style={{ cursor: 'pointer' }}>{name} <Text size={100}>{t.type === 'VIEW' ? '(view)' : ''}</Text></summary>
            <div style={{ paddingLeft: 12, fontSize: 12 }}>{t.cols.map(c => <div key={c}>{c}</div>)}</div></details>
        ))}
        {tables.size === 0 && <Text size={200}>No tables.</Text>}
      </Card>
      <div style={{ flex: '1 1 480px', display: 'grid', gap: 8, minWidth: 0 }}>
        <Card style={{ display: 'grid', gap: 8 }}>
          <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
            <Text>Database:</Text>
            <Select value={db} onChange={(_, d) => setDb(d.value)}>{dbNames.map(n => <option key={n}>{n}</option>)}</Select>
            <Button appearance="primary" icon={<Play20Regular />} disabled={run.isPending} onClick={() => run.mutate()}>{run.isPending ? 'Running…' : 'Run (Ctrl+Enter)'}</Button>
          </div>
          <Textarea ref={area} value={sql} onChange={(_, d) => setSql(d.value)} rows={10} resize="vertical" spellCheck={false}
            style={{ width: '100%', fontFamily: 'Consolas, monospace' }}
            onKeyDown={e => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); run.mutate() } }} />
        </Card>
        {error && <MessageBar intent="error"><MessageBarBody>{error}</MessageBarBody></MessageBar>}
        {result && <Text size={200}>Completed in {result.elapsedMs} ms. {result.resultSets.length === 0 ? 'Command(s) completed successfully.' : ''}</Text>}
        {result?.resultSets.map((rs, i) => (
          <Card key={i} style={{ padding: 0, overflow: 'auto', maxHeight: 420 }}>
            <Table size="small" aria-label={`Result ${i + 1}`}>
              <TableHeader><TableRow>{rs.columns.map((c, j) => <TableHeaderCell key={j}>{c || '(no name)'}</TableHeaderCell>)}</TableRow></TableHeader>
              <TableBody>{rs.rows.map((row, ri) => (
                <TableRow key={ri}>{row.map((v, ci) => <TableCell key={ci}>{v === null ? <i style={{ opacity: 0.5 }}>NULL</i> : String(v)}</TableCell>)}</TableRow>
              ))}</TableBody>
            </Table>
            <div style={{ padding: 6 }}><Text size={200}>{rs.rows.length} rows{rs.truncated ? ' (truncated to 1000)' : ''}</Text></div>
          </Card>
        ))}
      </div>
    </div>
  )
}
