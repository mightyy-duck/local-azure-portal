import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button, Field, Input, MessageBar, MessageBarBody, Text, Textarea } from '@fluentui/react-components'
import { Plus, Trash2, KeyRound } from 'lucide-react'
import { api } from '../api'
import { notify } from '../events'
import { Card, Loading, PageHeader } from '../ui'

interface Secret { keyId: string; hint: string; expires: number }
interface AppReg { appId: string; displayName: string; redirectUris: string[]; secrets: Secret[]; identifierUris: string[]; appRoles: { id: string; value: string }[]; assignedUsers: string[] }
interface User { oid: string; upn: string; name: string; roles: string[]; groups: string[] }
interface Info { tenantId: string; authority: string; issuer: string; openidConfiguration: string }

const code = { fontFamily: 'monospace', fontSize: 12, wordBreak: 'break-all' as const }

function AppCard({ app, users }: { app: AppReg; users: User[] }) {
  const qc = useQueryClient()
  const [uris, setUris] = useState(app.redirectUris.join('\n'))
  const [roles, setRoles] = useState(app.appRoles.map(r => r.value).join(', '))
  const [newSecret, setNewSecret] = useState<string>('')
  const refresh = () => qc.invalidateQueries({ queryKey: ['entra-apps'] })
  const save = useMutation({
    mutationFn: () => api(`/api/entra/apps/${app.appId}`, { method: 'PUT', body: JSON.stringify({
      redirectUris: uris.split('\n').map(s => s.trim()).filter(Boolean),
      appRoles: roles.split(',').map(s => s.trim()).filter(Boolean).map(v => ({ id: v, value: v, displayName: v })),
    }) }),
    onSuccess: () => { notify('success', 'App registration saved', ''); refresh() },
    onError: (e: Error) => notify('error', 'Could not save', e.message),
  })
  const del = useMutation({ mutationFn: () => api(`/api/entra/apps/${app.appId}`, { method: 'DELETE' }), onSuccess: refresh })
  const addSecret = useMutation({
    mutationFn: () => api<{ value: string }>(`/api/entra/apps/${app.appId}/secrets`, { method: 'POST' }),
    onSuccess: (s) => { setNewSecret(s.value); refresh() },
  })
  const delSecret = useMutation({ mutationFn: (id: string) => api(`/api/entra/apps/${app.appId}/secrets/${id}`, { method: 'DELETE' }), onSuccess: refresh })
  const assign = useMutation({
    mutationFn: (list: string[]) => api(`/api/entra/apps/${app.appId}`, { method: 'PUT', body: JSON.stringify({ assignedUsers: list }) }),
    onSuccess: refresh,
  })
  return (
    <Card style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 8 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between' }}>
        <Text weight="semibold" size={400}>{app.displayName}</Text>
        <Button icon={<Trash2 />} onClick={() => del.mutate()}>Delete</Button>
      </div>
      <div>Application (client) ID: <span style={code}>{app.appId}</span></div>
      <div>Application ID URI: <span style={code}>{app.identifierUris.join(', ')}</span></div>
      <Field label="Redirect URIs (one per line)"><Textarea value={uris} onChange={(_, d) => setUris(d.value)} rows={3} /></Field>
      <Field label="App roles (comma separated, appear in the roles claim of app-only tokens)"><Input value={roles} onChange={(_, d) => setRoles(d.value)} /></Field>
      <Button appearance="primary" onClick={() => save.mutate()} style={{ width: 120 }}>Save</Button>
      <Text weight="semibold">Client secrets</Text>
      {newSecret && <MessageBar intent="warning"><MessageBarBody>Copy the secret now, it is not shown again: <span style={code}>{newSecret}</span></MessageBarBody></MessageBar>}
      {app.secrets.map(s => (
        <div key={s.keyId} style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
          <span style={{ ...code, flex: 1 }}>{s.hint}*** (expires {new Date(s.expires * 1000).toLocaleDateString()})</span>
          <Button size="small" icon={<Trash2 />} aria-label="Delete secret" onClick={() => delSecret.mutate(s.keyId)} />
        </div>
      ))}
      <Button icon={<KeyRound />} onClick={() => addSecret.mutate()} style={{ width: 180 }}>New client secret</Button>
      <Text weight="semibold">Users and groups (empty = everyone can sign in)</Text>
      {users.map(u => {
        const on = app.assignedUsers.includes(u.oid)
        return <label key={u.oid} style={{ display: 'flex', gap: 8 }}>
          <input type="checkbox" checked={on} onChange={() => assign.mutate(on ? app.assignedUsers.filter(x => x !== u.oid) : [...app.assignedUsers, u.oid])} />
          {u.name} <span style={code}>{u.upn}</span>
        </label>
      })}
    </Card>
  )
}

export function AppRegistrations() {
  const qc = useQueryClient()
  const apps = useQuery({ queryKey: ['entra-apps'], queryFn: () => api<AppReg[]>('/api/entra/apps') })
  const users = useQuery({ queryKey: ['entra-users'], queryFn: () => api<User[]>('/api/entra/users') })
  const info = useQuery({ queryKey: ['entra-info'], queryFn: () => api<Info>('/api/entra/info') })
  const [name, setName] = useState('')
  const [uri, setUri] = useState('')
  const create = useMutation({
    mutationFn: () => api('/api/entra/apps', { method: 'POST', body: JSON.stringify({ displayName: name, redirectUris: uri.split(/[\s,]+/).filter(Boolean) }) }),
    onSuccess: () => { setName(''); setUri(''); qc.invalidateQueries({ queryKey: ['entra-apps'] }) },
    onError: (e: Error) => notify('error', 'Could not create', e.message),
  })
  if (apps.isLoading) return <Loading />
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12, maxWidth: 900 }}>
      <PageHeader title="App registrations" subtitle="Simulated Microsoft Entra ID for local development" />
      <MessageBar><MessageBarBody>
        Local identity provider: tokens and claims look like Entra v2.0 but nothing here is secure. Authority: <span style={code}>{info.data?.authority}</span>.
        Discovery: <span style={code}>{info.data?.openidConfiguration}</span>. Sign in with one of the local users: {(users.data ?? []).map(u => u.upn).join(', ')}.
      </MessageBarBody></MessageBar>
      <Card style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 8 }}>
        <Text weight="semibold" size={400}>New registration</Text>
        <Field label="Name"><Input value={name} onChange={(_, d) => setName(d.value)} /></Field>
        <Field label="Redirect URI (optional, e.g. http://localhost:3000/callback)"><Input value={uri} onChange={(_, d) => setUri(d.value)} /></Field>
        <Button appearance="primary" icon={<Plus />} disabled={!name.trim()} onClick={() => create.mutate()} style={{ width: 120 }}>Register</Button>
      </Card>
      {(apps.data ?? []).map(a => <AppCard key={a.appId} app={a} users={users.data ?? []} />)}
    </div>
  )
}
