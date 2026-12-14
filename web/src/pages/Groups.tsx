import { useState } from 'react'
import { Link } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Input,
  MessageBar, MessageBarBody, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow,
} from '@fluentui/react-components'
import { Plus, Trash2 } from 'lucide-react'
import { apis } from '../api'
import { ServiceIcon } from '../icons'
import { Card, Loading, PageHeader } from '../ui'
import { DeleteGroupDialog } from './DeleteGroupDialog'

export function Groups() {
  const qc = useQueryClient()
  const groups = useQuery({ queryKey: ['groups'], queryFn: apis.groups })
  const resources = useQuery({ queryKey: ['resources'], queryFn: apis.resources })
  const [name, setName] = useState('')
  const [confirm, setConfirm] = useState<string | null>(null)
  const add = useMutation({
    mutationFn: () => apis.putGroup(name),
    onSuccess: () => { setName(''); qc.invalidateQueries({ queryKey: ['groups'] }) },
  })
  if (groups.isLoading) return <Loading />
  const count = (g: string) => (resources.data ?? []).filter(r => r.id.split('/')[4].toLowerCase() === g.toLowerCase()).length
  return (
    <>
      <PageHeader title="Resource groups" />
      <div style={{ padding: '0 24px 24px', display: 'grid', gap: 12 }}>
        <div style={{ display: 'flex', gap: 8 }}>
          <Input placeholder="New group name" value={name} onChange={(_, d) => setName(d.value)} />
          <Button icon={<Plus />} appearance="primary" disabled={!name || add.isPending} onClick={() => add.mutate()}>Create</Button>
        </div>
        {add.error && <MessageBar intent="error"><MessageBarBody>{(add.error as Error).message}</MessageBarBody></MessageBar>}
        <Card style={{ padding: 0 }}>
          <Table aria-label="Resource groups">
            <TableHeader><TableRow><TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Resources</TableHeaderCell><TableHeaderCell /></TableRow></TableHeader>
            <TableBody>
              {(groups.data ?? []).map(g => (
                <TableRow key={g.id}>
                  <TableCell><ServiceIcon type="resourcegroup" /> <Link to="/group/$rg" params={{ rg: g.name }}>{g.name}</Link></TableCell><TableCell>{count(g.name)}</TableCell>
                  <TableCell><Button size="small" appearance="subtle" icon={<Trash2 />} aria-label={`Delete ${g.name}`} onClick={() => setConfirm(g.name)} /></TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Card>
      </div>
      <DeleteGroupDialog rg={confirm} onClose={() => setConfirm(null)} />
    </>
  )
}
