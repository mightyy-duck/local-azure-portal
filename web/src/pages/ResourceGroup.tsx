import { useMemo, useState } from 'react'
import { Link, useNavigate, useParams } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Breadcrumb, BreadcrumbButton, BreadcrumbDivider, BreadcrumbItem, Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface,
  DialogTitle, DialogTrigger, Dropdown, Input, MessageBar, MessageBarBody, Option, Table, TableBody, TableCell, TableHeader, TableHeaderCell,
  TableRow, Text, tokens,
} from '@fluentui/react-components'
import { Add20Regular, ArrowClockwise20Regular, Delete20Regular } from '@fluentui/react-icons'
import { apis, SUB } from '../api'
import { ServiceIcon } from '../icons'
import { Card, friendlyType, Loading, resourceLink, StatusBadge } from '../ui'

export function ResourceGroup() {
  const { rg } = useParams({ from: '/group/$rg' })
  const nav = useNavigate()
  const qc = useQueryClient()
  const groups = useQuery({ queryKey: ['groups'], queryFn: apis.groups })
  const all = useQuery({ queryKey: ['resources'], queryFn: apis.resources })
  const [filter, setFilter] = useState('')
  const [typeFilter, setTypeFilter] = useState('all')
  const [groupBy, setGroupBy] = useState(false)
  const [confirm, setConfirm] = useState(false)

  const group = groups.data?.find(g => g.name.toLowerCase() === rg.toLowerCase())
  const rows = useMemo(
    () => (all.data ?? []).filter(r => r.id.split('/')[4].toLowerCase() === rg.toLowerCase())
      .filter(r => (typeFilter === 'all' || r.type === typeFilter) && (r.name + r.type).toLowerCase().includes(filter.toLowerCase())),
    [all.data, rg, filter, typeFilter],
  )
  const inGroup = (all.data ?? []).filter(r => r.id.split('/')[4].toLowerCase() === rg.toLowerCase())
  const types = [...new Set(inGroup.map(r => r.type))].sort()
  const del = useMutation({
    mutationFn: () => apis.deleteGroup(rg),
    onSuccess: () => { qc.invalidateQueries(); nav({ to: '/groups' }) },
  })

  if (groups.isLoading || all.isLoading) return <Loading />
  if (!group) return <div style={{ padding: 24 }}><MessageBar intent="error"><MessageBarBody>Resource group “{rg}” was not found.</MessageBarBody></MessageBar></div>

  const byType = groupBy ? types.map(t => ({ t, items: rows.filter(r => r.type === t) })).filter(x => x.items.length) : [{ t: '', items: rows }]
  return (
    <div>
      <div style={{ padding: '12px 24px 0' }}>
        <Breadcrumb>
          <BreadcrumbItem><BreadcrumbButton onClick={() => nav({ to: '/' })}>Home</BreadcrumbButton></BreadcrumbItem><BreadcrumbDivider />
          <BreadcrumbItem><BreadcrumbButton onClick={() => nav({ to: '/groups' })}>Resource groups</BreadcrumbButton></BreadcrumbItem><BreadcrumbDivider />
          <BreadcrumbItem><BreadcrumbButton current>{group.name}</BreadcrumbButton></BreadcrumbItem>
        </Breadcrumb>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}><ServiceIcon type="resourcegroup" size={36} /><Text as="h1" size={600} weight="semibold" block style={{ margin: '4px 0' }}>{group.name}</Text></div>
        <Text style={{ color: tokens.colorNeutralForeground3 }}>Resource group</Text>
      </div>
      <div style={{ display: 'flex', gap: 8, padding: '8px 24px' }}>
        <Button appearance="primary" icon={<Add20Regular />} onClick={() => nav({ to: '/create', search: { rg } })}>Create</Button>
        <Button icon={<ArrowClockwise20Regular />} onClick={() => all.refetch()}>Refresh</Button>
        <Button icon={<Delete20Regular />} onClick={() => setConfirm(true)}>Delete resource group</Button>
      </div>
      <div style={{ padding: '0 24px 24px', display: 'grid', gap: 16 }}>
        <Card>
          <Text weight="semibold" size={400} block style={{ marginBottom: 8 }}>Essentials</Text>
          <div style={{ display: 'grid', gridTemplateColumns: '180px 1fr', rowGap: 6 }}>
            <Text style={{ color: tokens.colorNeutralForeground3 }}>Subscription</Text><Text>Local subscription</Text>
            <Text style={{ color: tokens.colorNeutralForeground3 }}>Subscription ID</Text><Text>{SUB}</Text>
            <Text style={{ color: tokens.colorNeutralForeground3 }}>Location</Text><Text>{group.location}</Text>
            <Text style={{ color: tokens.colorNeutralForeground3 }}>Tags</Text>
            <Text>{Object.keys(group.tags).length ? Object.entries(group.tags).map(([k, v]) => `${k}: ${v}`).join(', ') : '—'}</Text>
          </div>
        </Card>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
          <Input placeholder="Filter for any field…" value={filter} onChange={(_, d) => setFilter(d.value)} style={{ minWidth: 260 }} />
          <Dropdown value={typeFilter === 'all' ? 'All types' : friendlyType(typeFilter)} selectedOptions={[typeFilter]} onOptionSelect={(_, d) => setTypeFilter(d.optionValue ?? 'all')}>
            <Option value="all">All types</Option>
            {types.map(t => <Option key={t} value={t}>{friendlyType(t)}</Option>)}
          </Dropdown>
          <Button appearance={groupBy ? 'primary' : 'secondary'} onClick={() => setGroupBy(g => !g)}>Group by type</Button>
          <Text size={200}>{rows.length} of {inGroup.length} records</Text>
        </div>
        <Card style={{ padding: 0 }}>
          <Table aria-label="Resources in group">
            <TableHeader><TableRow><TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Type</TableHeaderCell><TableHeaderCell>Location</TableHeaderCell><TableHeaderCell>Status</TableHeaderCell></TableRow></TableHeader>
            <TableBody>
              {byType.flatMap(({ t, items }) => [
                ...(groupBy ? [<TableRow key={`h-${t}`}><TableCell colSpan={4} style={{ fontWeight: 600, background: tokens.colorNeutralBackground3 }}>{friendlyType(t)} ({items.length})</TableCell></TableRow>] : []),
                ...items.map(r => (
                  <TableRow key={r.id}>
                    <TableCell><ServiceIcon type={r.type} /> <Link {...resourceLink(r.id)}>{r.name}</Link></TableCell>
                    <TableCell>{friendlyType(r.type)}</TableCell><TableCell>{r.location}</TableCell><TableCell><StatusBadge r={r} /></TableCell>
                  </TableRow>)),
              ])}
            </TableBody>
          </Table>
          {rows.length === 0 && <div style={{ padding: 16 }}><Text>{inGroup.length ? 'No resources match the filter.' : 'This resource group is empty.'}</Text></div>}
        </Card>
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>As in Azure, resource groups are flat (they cannot be nested). Child items such as databases, containers and secrets live inside their resource.</Text>
      </div>
      <Dialog open={confirm} onOpenChange={(_, d) => setConfirm(d.open)}>
        <DialogSurface><DialogBody>
          <DialogTitle>Delete resource group “{rg}”?</DialogTitle>
          <DialogContent>This deletes all {inGroup.length} resources in the group, including their containers and data.
            {del.error ? <MessageBar intent="error"><MessageBarBody>{(del.error as Error).message}</MessageBarBody></MessageBar> : null}</DialogContent>
          <DialogActions>
            <DialogTrigger disableButtonEnhancement><Button>Cancel</Button></DialogTrigger>
            <Button appearance="primary" disabled={del.isPending} onClick={() => del.mutate()}>{del.isPending ? 'Deleting…' : 'Delete'}</Button>
          </DialogActions>
        </DialogBody></DialogSurface>
      </Dialog>
    </div>
  )
}
