import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Field, Input, MessageBar, MessageBarBody, Text, tokens,
} from '@fluentui/react-components'
import { apis } from '../api'
import { ServiceIcon } from '../icons'
import { friendlyType } from '../ui'

/**
 * Azure-style confirmation: lists everything inside the group that will be destroyed and requires
 * typing the exact group name before the Delete button is enabled.
 */
export function DeleteGroupDialog({ rg, onClose, onDeleted }: { rg: string | null; onClose: () => void; onDeleted?: () => void }) {
  const qc = useQueryClient()
  const [typed, setTyped] = useState('')
  const all = useQuery({ queryKey: ['resources'], queryFn: apis.resources, enabled: !!rg })
  const items = (all.data ?? []).filter(r => rg && r.id.split('/')[4].toLowerCase() === rg.toLowerCase())
  const del = useMutation({
    mutationFn: () => apis.deleteGroup(rg!),
    onSuccess: () => { qc.invalidateQueries(); setTyped(''); onClose(); onDeleted?.() },
  })
  const close = () => { setTyped(''); del.reset(); onClose() }
  const ok = !!rg && typed === rg
  return (
    <Dialog open={!!rg} onOpenChange={(_, d) => !d.open && close()}>
      <DialogSurface style={{ maxWidth: 560 }}><DialogBody>
        <DialogTitle>Delete a resource group</DialogTitle>
        <DialogContent style={{ display: 'grid', gap: 12 }}>
          <MessageBar intent="warning"><MessageBarBody>
            Deleting “{rg}” permanently removes everything below, including the containers and all stored data. This cannot be undone.
          </MessageBarBody></MessageBar>
          <div>
            <Text weight="semibold" block>Resources to be deleted ({items.length})</Text>
            <div style={{ maxHeight: 220, overflow: 'auto', border: `1px solid ${tokens.colorNeutralStroke2}`, borderRadius: 4, marginTop: 4 }}>
              {items.length === 0 && <div style={{ padding: 8 }}><Text>This group is empty.</Text></div>}
              {items.map(r => (
                <div key={r.id} style={{ display: 'flex', gap: 8, alignItems: 'center', padding: '6px 8px', borderBottom: `1px solid ${tokens.colorNeutralStroke3}` }}>
                  <ServiceIcon type={r.type} />
                  <Text weight="semibold">{r.name}</Text>
                  <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>{friendlyType(r.type)}</Text>
                  <Text size={200} style={{ marginLeft: 'auto' }}>{String(r.properties.powerState ?? r.properties.provisioningState ?? '')}</Text>
                </div>
              ))}
            </div>
          </div>
          <Field label={<>Type the resource group name <b>{rg}</b> to confirm deletion</>}>
            <Input value={typed} onChange={(_, d) => setTyped(d.value)} placeholder={rg ?? ''} autoComplete="off"
              onKeyDown={e => { if (e.key === 'Enter' && ok && !del.isPending) del.mutate() }} />
          </Field>
          {del.error && <MessageBar intent="error"><MessageBarBody>{(del.error as Error).message}</MessageBarBody></MessageBar>}
        </DialogContent>
        <DialogActions>
          <Button onClick={close}>Cancel</Button>
          <Button appearance="primary" disabled={!ok || del.isPending} onClick={() => del.mutate()}>{del.isPending ? 'Deleting…' : 'Delete'}</Button>
        </DialogActions>
      </DialogBody></DialogSurface>
    </Dialog>
  )
}
