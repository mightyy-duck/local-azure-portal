import { useState } from 'react'
import { useNavigate } from '@tanstack/react-router'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import {
  Button, Checkbox, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, DialogTrigger, MessageBar, MessageBarBody, Text,
} from '@fluentui/react-components'
import { api } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

/** Card + dialog that creates one of every service, filled with example data. */
export function SamplesCard() {
  const [open, setOpen] = useState(false)
  const [eula, setEula] = useState(false)
  const nav = useNavigate()
  const qc = useQueryClient()
  const load = useMutation({
    mutationFn: () => api<{ items: { resource: string; status: string }[] }>('/api/samples/load', { method: 'POST', body: JSON.stringify({ acceptEula: true }) }),
    onSuccess: r => {
      setOpen(false)
      notify('info', 'Loading sample environment', `${r.items.filter(i => i.status === 'creating').length} services are being created and filled with example data.`)
      qc.invalidateQueries({ queryKey: ['resources'] }); qc.invalidateQueries({ queryKey: ['groups'] })
      nav({ to: '/resources', search: { q: 'samples' } })
    },
  })
  return (
    <>
      <Card style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 16 }}>
        <div>
          <Text weight="semibold" block>Try it with sample data</Text>
          <Text size={200}>Creates a “samples” resource group with Redis, Storage, Key Vault, SQL Server and Cosmos DB, each filled with example data.</Text>
        </div>
        <Button appearance="primary" onClick={() => setOpen(true)}>Load sample environment</Button>
      </Card>
      <Dialog open={open} onOpenChange={(_, d) => setOpen(d.open)}>
        <DialogSurface><DialogBody>
          <DialogTitle>Load sample environment</DialogTitle>
          <DialogContent style={{ display: 'grid', gap: 8 }}>
            <Text>This starts five containers (about 4 GB of RAM in total) and may download large images the first time (SQL Server and Cosmos DB are about 1.5 GB each). Services that already exist are left alone.</Text>
            <Checkbox checked={eula} onChange={(_, d) => setEula(!!d.checked)} label="I accept the SQL Server Developer edition and Azure Cosmos DB emulator license terms from Microsoft." />
            {load.error ? <MessageBar intent="error"><MessageBarBody>{(load.error as Error).message}</MessageBarBody></MessageBar> : null}
          </DialogContent>
          <DialogActions>
            <DialogTrigger disableButtonEnhancement><Button>Cancel</Button></DialogTrigger>
            <Button appearance="primary" disabled={!eula || load.isPending} onClick={() => load.mutate()}>{load.isPending ? 'Starting…' : 'Load'}</Button>
          </DialogActions>
        </DialogBody></DialogSurface>
      </Dialog>
    </>
  )
}
