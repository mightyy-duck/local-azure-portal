import { useState } from 'react'
import { Link } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, DialogTrigger, Input,
  MessageBar, MessageBarBody, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow,
} from '@fluentui/react-components'
import { Add20Regular, Delete20Regular } from '@fluentui/react-icons'
import { apis } from '../api'
import { ServiceIcon } from '../icons'
import { Card, Loading, PageHeader } from '../ui'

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
  const del = useMutation({
    mutationFn: (n: string) => apis.deleteGroup(n),
    onSuccess: () => { setConfirm(null); qc.invalidateQueries({ queryKey: ['groups'] }); qc.invalidateQueries({ queryKey: ['resources'] }) },
  })
  if (groups.isLoading) return <Loading />
  const count = (g: string) => (resources.data ?? []).filter(r => r.id.split('/')[4].toLowerCase() === g.toLowerCase()).length
  return (
    <>
      <PageHeader title="Resource groups" />
      <div style={{ padding: '0 24px 24px', display: 'grid', gap: 12 }}>
        <div style={{ display: 'flex', gap: 8 }}>
          <Input placeholder="New group name" value={name} onChange={(_, d) => setName(d.value)} />
          <Button icon={<Add20Regular />} appearance="primary" disabled={!name || add.isPending} onClick={() => add.mutate()}>Create</Button>
        </div>
        {add.error && <MessageBar intent="error"><MessageBarBody>{(add.error as Error).message}</MessageBarBody></MessageBar>}
        {del.error && <MessageBar intent="error"><MessageBarBody>{(del.error as Error).message}</MessageBarBody></MessageBar>}
        <Card style={{ padding: 0 }}>
          <Table aria-label="Resource groups">
            <TableHeader><TableRow><TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Resources</TableHeaderCell><TableHeaderCell /></TableRow></TableHeader>
            <TableBody>
              {(groups.data ?? []).map(g => (
                <TableRow key={g.id}>
                  <TableCell><ServiceIcon type="resourcegroup" /> <Link to="/group/$rg" params={{ rg: g.name }}>{g.name}</Link></TableCell><TableCell>{count(g.name)}</TableCell>
                  <TableCell><Button size="small" appearance="subtle" icon={<Delete20Regular />} aria-label={`Delete ${g.name}`} onClick={() => setConfirm(g.name)} /></TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Card>
      </div>
      <Dialog open={!!confirm} onOpenChange={(_, d) => !d.open && setConfirm(null)}>
        <DialogSurface><DialogBody>
          <DialogTitle>Delete resource group “{confirm}”?</DialogTitle>
          <DialogContent>This deletes all {confirm ? count(confirm) : 0} resources in the group, including their containers and data.</DialogContent>
          <DialogActions>
            <DialogTrigger disableButtonEnhancement><Button>Cancel</Button></DialogTrigger>
            <Button appearance="primary" disabled={del.isPending} onClick={() => confirm && del.mutate(confirm)}>{del.isPending ? 'Deleting…' : 'Delete'}</Button>
          </DialogActions>
        </DialogBody></DialogSurface>
      </Dialog>
    </>
  )
}
