import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button, Dropdown, Field, Input, MessageBar, MessageBarBody, Option, Switch, Text } from '@fluentui/react-components'
import { Save } from 'lucide-react'
import { api, type Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

interface AppReg { appId: string; displayName: string }
const ACTIONS = ['RedirectToLoginPage', 'Return401', 'Return403', 'AllowAnonymous']

export default function WebAppAuth({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const a = (r.properties.authSettings ?? {}) as Record<string, any>
  const [enabled, setEnabled] = useState<boolean>(!!a.enabled)
  const [clientId, setClientId] = useState<string>(a.clientId ?? '')
  const [secret, setSecret] = useState('')
  const [action, setAction] = useState<string>(a.unauthenticatedAction ?? 'RedirectToLoginPage')
  const [require, setRequire] = useState<boolean>(a.requireAuthentication !== false)
  const apps = useQuery({ queryKey: ['entra-apps'], queryFn: () => api<AppReg[]>('/api/entra/apps') })
  const save = useMutation({
    mutationFn: () => api(`${r.id}/configure`, { method: 'POST', body: JSON.stringify({ authSettings: {
      enabled, clientId, clientSecret: secret || undefined, requireAuthentication: require, unauthenticatedAction: action, autoRegister: true } }) }),
    onSuccess: () => { notify('success', 'Authentication saved', 'The app was restarted.'); setSecret(''); qc.invalidateQueries({ queryKey: ['resource'] }) },
    onError: (e: Error) => notify('error', 'Could not save authentication', e.message),
  })
  const port = (r.properties.ports as { main?: number } | undefined)?.main
  return (
    <Card style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 10, maxWidth: 760 }}>
      <Text weight="semibold" size={400}>Authentication (Easy Auth)</Text>
      <MessageBar><MessageBarBody>
        The portal puts an authentication proxy in front of the app and signs users in with the simulated Entra ID (see App registrations).
        The app receives <code>X-MS-CLIENT-PRINCIPAL*</code> and <code>X-MS-TOKEN-AAD-*</code> headers; <code>/.auth/me</code>, <code>/.auth/login/aad</code>{' '}
        and <code>/.auth/logout</code> work like App Service. The callback URL <code>http://localhost:{port}/.auth/login/aad/callback</code> is added to the registration automatically.
      </MessageBarBody></MessageBar>
      <Switch checked={enabled} onChange={(_, d) => setEnabled(d.checked)} label="Enable App Service authentication" />
      <Field label="App registration (client ID)">
        <Dropdown value={(apps.data ?? []).find(x => x.appId === clientId)?.displayName ?? clientId} selectedOptions={[clientId]} onOptionSelect={(_, d) => setClientId(d.optionValue ?? '')}>
          {(apps.data ?? []).map(x => <Option key={x.appId} value={x.appId} text={x.displayName}>{x.displayName} ({x.appId})</Option>)}
        </Dropdown>
      </Field>
      <Field label={a.hasSecret ? 'Client secret (leave empty to keep the current one)' : 'Client secret (optional, from the registration)'}><Input type="password" value={secret} onChange={(_, d) => setSecret(d.value)} /></Field>
      <Switch checked={require} onChange={(_, d) => setRequire(d.checked)} label="Require authentication" />
      <Field label="Unauthenticated requests">
        <Dropdown value={action} selectedOptions={[action]} onOptionSelect={(_, d) => setAction(d.optionValue ?? action)}>
          {ACTIONS.map(x => <Option key={x} value={x}>{x}</Option>)}
        </Dropdown>
      </Field>
      <Button appearance="primary" icon={<Save />} disabled={save.isPending || (enabled && !clientId)} onClick={() => save.mutate()} style={{ width: 160 }}>
        {save.isPending ? 'Restarting…' : 'Save'}
      </Button>
    </Card>
  )
}
