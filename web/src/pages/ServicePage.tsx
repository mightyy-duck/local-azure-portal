import { useMemo, useState } from 'react'
import { Link, useNavigate, useParams, useSearch } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Input, MessageBar, MessageBarBody, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, tokens,
} from '@fluentui/react-components'
import { Play, Plus, RefreshCw, Square, Trash2 } from 'lucide-react'
import { apis } from '../api'
import { ServiceIcon } from '../icons'
import { notify } from '../events'
import { Card, Loading, resourceLink, StatusBadge } from '../ui'
import { findService, kindOf, useServices } from '../services'

/** Service landing page (like "Storage accounts" in Azure): overview, create, and the list of this type. */
export function ServicePage() {
  const { ns, rtype } = useParams({ from: '/service/$ns/$rtype' })
  const { kind } = useSearch({ from: '/service/$ns/$rtype' })
  const type = `${ns}/${rtype}`
  const nav = useNavigate()
  const qc = useQueryClient()
  const catalog = useServices()
  const all = useQuery({ queryKey: ['resources'], queryFn: apis.resources })
  const [filter, setFilter] = useState('')
  const [selected, setSelected] = useState<string[]>([])
  const item = findService(catalog.data, type, kind)
  const mine = useMemo(() => (all.data ?? []).filter(r => r.type.toLowerCase() === type.toLowerCase() && (!item?.kind || kindOf(r) === item.kind)), [all.data, type, item?.kind])
  const rows = mine.filter(r => (r.name + r.id).toLowerCase().includes(filter.toLowerCase()))
  const running = mine.filter(r => r.properties.powerState === 'Running').length
  const failed = mine.filter(r => r.properties.provisioningState === 'Failed').length

  const bulk = useMutation({
    mutationFn: async (a: 'start' | 'stop' | 'delete') => {
      for (const id of selected) {
        if (a === 'delete') await apis.deleteResource(id)
        else await apis.action(id, a)
      }
    },
    onSuccess: (_, a) => { notify('success', `${a} completed for ${selected.length} resource(s)`); setSelected([]); qc.invalidateQueries({ queryKey: ['resources'] }) },
    onError: (e: Error, a) => notify('error', `${a} failed`, e.message),
  })

  if (catalog.isLoading || all.isLoading) return <Loading />
  if (!item) return <div style={{ padding: 24 }}><MessageBar intent="error"><MessageBarBody>Unknown service “{type}”.</MessageBarBody></MessageBar></div>
  const toggle = (id: string) => setSelected(s => (s.includes(id) ? s.filter(x => x !== id) : [...s, id]))
  const create = () => nav({ to: '/create/$ns/$rtype', params: { ns, rtype }, search: { rg: '', kind: item?.kind ?? '' } })

  return (
    <div>
      <div style={{ padding: '16px 24px 0', display: 'flex', gap: 12, alignItems: 'center' }}>
        <ServiceIcon type={item.icon} size={44} />
        <div>
          <Text as="h1" size={600} weight="semibold" block style={{ margin: 0 }}>{item.title}</Text>
          <Text style={{ color: tokens.colorNeutralForeground3 }}>{item.category} · Local subscription</Text>
        </div>
      </div>
      <div style={{ display: 'flex', gap: 8, padding: '12px 24px', flexWrap: 'wrap' }}>
        <Button appearance="primary" icon={<Plus />} onClick={create}>Create</Button>
        <Button icon={<RefreshCw />} onClick={() => all.refetch()}>Refresh</Button>
        <Button icon={<Play />} disabled={!selected.length || bulk.isPending} onClick={() => bulk.mutate('start')}>Start</Button>
        <Button icon={<Square />} disabled={!selected.length || bulk.isPending} onClick={() => bulk.mutate('stop')}>Stop</Button>
        <Button icon={<Trash2 />} disabled={!selected.length || bulk.isPending}
          onClick={() => confirm(`Delete ${selected.length} resource(s) and their data?`) && bulk.mutate('delete')}>Delete</Button>
      </div>
      <div style={{ padding: '0 24px 24px', display: 'grid', gap: 16 }}>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))', gap: 12 }}>
          <Card>
            <Text weight="semibold" block>About</Text>
            <Text size={200} block>{item.description}</Text>
            <Text size={200} block style={{ color: tokens.colorNeutralForeground3, marginTop: 6 }}>Needs about {item.est_ram_mb} MB of RAM per instance. Resource type: {item.resource_type}</Text>
          </Card>
          <Card>
            <Text weight="semibold" block>Overview</Text>
            <div style={{ display: 'flex', gap: 24, marginTop: 6 }}>
              <div><Text size={700} weight="semibold" block>{mine.length}</Text><Text size={200}>Total</Text></div>
              <div><Text size={700} weight="semibold" block>{running}</Text><Text size={200}>Running</Text></div>
              <div><Text size={700} weight="semibold" block style={{ color: failed ? tokens.colorPaletteRedForeground1 : undefined }}>{failed}</Text><Text size={200}>Failed</Text></div>
            </div>
          </Card>
        </div>
        {mine.length > 0 && <Input placeholder={`Filter ${item.title} resources…`} value={filter} onChange={(_, d) => setFilter(d.value)} style={{ maxWidth: 360 }} />}
        <Card style={{ padding: 0 }}>
          {mine.length === 0 ? (
            <div style={{ padding: 32, textAlign: 'center', display: 'grid', gap: 12, justifyItems: 'center' }}>
              <ServiceIcon type={item.icon} size={64} />
              <Text weight="semibold" size={400}>No {item.title} resources to display</Text>
              <Text size={200}>{item.description}</Text>
              <Button appearance="primary" icon={<Plus />} onClick={create}>Create {item.title}</Button>
            </div>
          ) : (
            <Table aria-label={item.title}>
              <TableHeader><TableRow>
                <TableHeaderCell style={{ width: 32 }} /><TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Resource group</TableHeaderCell>
                <TableHeaderCell>Location</TableHeaderCell><TableHeaderCell>Status</TableHeaderCell>
              </TableRow></TableHeader>
              <TableBody>
                {rows.map(r => (
                  <TableRow key={r.id}>
                    <TableCell><input type="checkbox" aria-label={`Select ${r.name}`} checked={selected.includes(r.id)} onChange={() => toggle(r.id)} /></TableCell>
                    <TableCell><ServiceIcon type={r.type} kind={kindOf(r)} /> <Link {...resourceLink(r.id)}>{r.name}</Link></TableCell>
                    <TableCell><Link to="/group/$rg" params={{ rg: r.id.split('/')[4] }}>{r.id.split('/')[4]}</Link></TableCell>
                    <TableCell>{r.location}</TableCell>
                    <TableCell><StatusBadge r={r} /></TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </Card>
      </div>
    </div>
  )
}
