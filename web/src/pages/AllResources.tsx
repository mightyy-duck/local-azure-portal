import { useMemo, useState } from 'react'
import { Link, useNavigate, useSearch } from '@tanstack/react-router'
import { useQuery } from '@tanstack/react-query'
import { Button, Input, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text } from '@fluentui/react-components'
import { Plus, RefreshCw } from 'lucide-react'
import { apis } from '../api'
import { ServiceIcon } from '../icons'
import { Card, friendlyType, Loading, PageHeader, resourceLink, StatusBadge } from '../ui'

export function AllResources() {
  const { q } = useSearch({ from: '/resources' })
  const nav = useNavigate()
  const { data, isLoading, refetch } = useQuery({ queryKey: ['resources'], queryFn: apis.resources })
  const [filter, setFilter] = useState(q)
  const rows = useMemo(
    () => (data ?? []).filter(r => (r.name + r.type + r.id).toLowerCase().includes(filter.toLowerCase())),
    [data, filter],
  )
  if (isLoading) return <Loading />
  return (
    <>
      <PageHeader title="All resources" actions={<>
        <Button icon={<Plus />} appearance="primary" onClick={() => nav({ to: '/create', search: { rg: '' } })}>Create</Button>
        <Button icon={<RefreshCw />} onClick={() => refetch()}>Refresh</Button>
      </>} />
      <div style={{ padding: '0 24px 24px', display: 'grid', gap: 12 }}>
        <Input placeholder="Filter for any field…" value={filter} onChange={(_, d) => setFilter(d.value)} style={{ maxWidth: 360 }} />
        <Card style={{ padding: 0 }}>
          <Table aria-label="Resources">
            <TableHeader><TableRow>
              <TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Type</TableHeaderCell>
              <TableHeaderCell>Resource group</TableHeaderCell><TableHeaderCell>Status</TableHeaderCell>
            </TableRow></TableHeader>
            <TableBody>
              {rows.map(r => (
                <TableRow key={r.id}>
                  <TableCell><ServiceIcon type={r.type} kind={(r.properties?.kind as string) ?? 'functionapp'} /> <Link {...resourceLink(r.id)}>{r.name}</Link></TableCell>
                  <TableCell>{friendlyType(r.type)}</TableCell>
                  <TableCell>{r.id.split('/')[4]}</TableCell>
                  <TableCell><StatusBadge r={r} /></TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          {rows.length === 0 && <div style={{ padding: 16 }}><Text>No resources to display.</Text></div>}
        </Card>
      </div>
    </>
  )
}
