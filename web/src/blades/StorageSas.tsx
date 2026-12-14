import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Button, Checkbox, Field, Input, MessageBar, MessageBarBody, Select, Text, tokens } from '@fluentui/react-components'
import { Copy } from 'lucide-react'
import { dataCall, type Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

const SERVICES: [string, string][] = [['b', 'Blob'], ['q', 'Queue'], ['t', 'Table']]
const RTYPES: [string, string][] = [['s', 'Service'], ['c', 'Container'], ['o', 'Object']]
const PERMS: [string, string][] = [['r', 'Read'], ['w', 'Write'], ['d', 'Delete'], ['l', 'List'], ['a', 'Add'], ['c', 'Create'], ['u', 'Update'], ['p', 'Process']]

const toggle = (cur: string, c: string) => (cur.includes(c) ? cur.replace(c, '') : cur + c)
// permissions must be in the canonical order for the signature to match
const order = (s: string, canon: string) => [...canon].filter(c => s.includes(c)).join('')

/** Account-level shared access signature generator (like Azure's "Shared access signature" blade). */
export default function StorageSas({ resource: r }: { resource: Resource }) {
  const [services, setServices] = useState('b')
  const [rtypes, setRtypes] = useState('sco')
  const [perms, setPerms] = useState('rl')
  const [hours, setHours] = useState('24')
  const [key, setKey] = useState('key1')
  const [protocol, setProtocol] = useState('https,http')
  const gen = useMutation({
    mutationFn: () => dataCall<{ sasToken: string; blobServiceSasUrl: string; queueServiceSasUrl: string; tableServiceSasUrl: string; expiry: string }>(r, 'sas', {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ services: order(services, 'bqft'), resourceTypes: order(rtypes, 'sco'), permissions: order(perms, 'rwdlacupx'), expiryHours: Number(hours) || 24, key, protocol }),
    }),
    onError: (e: Error) => notify('error', 'Could not generate SAS', e.message),
  })
  const group = (title: string, items: [string, string][], value: string, set: (v: string) => void) => (
    <Field label={title}><div style={{ display: 'flex', flexWrap: 'wrap', gap: 12 }}>
      {items.map(([c, l]) => <Checkbox key={c} label={l} checked={value.includes(c)} onChange={() => set(toggle(value, c))} />)}
    </div></Field>
  )
  const out: [string, string | undefined][] = [['SAS token', gen.data?.sasToken], ['Blob service SAS URL', gen.data?.blobServiceSasUrl],
    ['Queue service SAS URL', gen.data?.queueServiceSasUrl], ['Table service SAS URL', gen.data?.tableServiceSasUrl]]
  return (
    <div style={{ display: 'grid', gap: 12, maxWidth: 820 }}>
      <Card style={{ display: 'grid', gap: 12 }}>
        <Text weight="semibold" size={400}>Shared access signature</Text>
        {group('Allowed services', SERVICES, services, setServices)}
        {group('Allowed resource types', RTYPES, rtypes, setRtypes)}
        {group('Allowed permissions', PERMS, perms, setPerms)}
        <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap' }}>
          <Field label="Valid for (hours)"><Input type="number" value={hours} onChange={(_, d) => setHours(d.value)} /></Field>
          <Field label="Signing key"><Select value={key} onChange={(_, d) => setKey(d.value)}><option value="key1">key1</option><option value="key2">key2</option></Select></Field>
          <Field label="Allowed protocols"><Select value={protocol} onChange={(_, d) => setProtocol(d.value)}><option value="https,http">HTTPS and HTTP</option><option value="https">HTTPS only</option></Select></Field>
        </div>
        <div><Button appearance="primary" disabled={gen.isPending || !services || !rtypes || !perms} onClick={() => gen.mutate()}>Generate SAS and connection string</Button></div>
      </Card>
      {gen.data && (
        <Card style={{ display: 'grid', gap: 8 }}>
          <MessageBar intent="info"><MessageBarBody>Expires {gen.data.expiry}. Anyone with this token has the selected access until then; regenerate the signing key to revoke it.</MessageBarBody></MessageBar>
          {out.map(([label, v]) => v && (
            <Field key={label} label={label}>
              <div style={{ display: 'flex', gap: 4 }}>
                <Input readOnly value={v} style={{ flex: 1, fontFamily: 'monospace' }} />
                <Button aria-label={`Copy ${label}`} icon={<Copy />} onClick={() => { navigator.clipboard?.writeText(v); notify('info', 'Copied', label) }} />
              </div>
            </Field>
          ))}
          <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Signed with the account key; Azurite verifies it like the real service.</Text>
        </Card>
      )}
    </div>
  )
}
