import { useEffect, useState } from 'react'
import { Link as RLink, useNavigate, useParams, useSearch } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Dropdown, Field, Input, Link, MessageBar, MessageBarBody, Option, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, tokens,
} from '@fluentui/react-components'
import { ChevronDown, ChevronRight, Copy, Globe, Plus, Save, Slash, Trash2, XCircle, CheckCircle2 } from 'lucide-react'
import { api } from '../api'
import { notify } from '../events'
import { Card, Loading } from '../ui'
import { addService } from '../recents'
import { MenuIcon } from '../menuIcons'
import { ServiceIcon } from '../icons'
import { AUDIENCE, fmtDate, listApps, nowSec, putApp, type AppReg, type Info, type User } from './entra'
import { EndpointsDialog } from './AppRegistrations'

const muted = { color: tokens.colorNeutralForeground3 }
const mono = { fontFamily: 'ui-monospace, Consolas, monospace' }
const grid = { display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12 } as const

const MENU: { key: string; title: string; group?: string }[] = [
  { key: 'overview', title: 'Overview' }, { key: 'quickstart', title: 'Quickstart' }, { key: 'integration', title: 'Integration assistant' },
  { key: 'diagnose', title: 'Diagnose and solve problems' },
  { key: 'branding', title: 'Branding & properties', group: 'Manage' }, { key: 'authentication', title: 'Authentication', group: 'Manage' },
  { key: 'secrets', title: 'Certificates & secrets', group: 'Manage' }, { key: 'token', title: 'Token configuration', group: 'Manage' },
  { key: 'permissions', title: 'API permissions', group: 'Manage' }, { key: 'expose', title: 'Expose an API', group: 'Manage' },
  { key: 'roles', title: 'App roles', group: 'Manage' }, { key: 'owners', title: 'Owners', group: 'Manage' },
  { key: 'rolesadmin', title: 'Roles and administrators', group: 'Manage' }, { key: 'users', title: 'Users and groups (local)', group: 'Manage' },
  { key: 'manifest', title: 'Manifest', group: 'Manage' },
  { key: 'support', title: 'New support request', group: 'Support + Troubleshooting' },
]

function Copyable({ v }: { v: string }) {
  return <span style={{ display: 'inline-flex', gap: 4, alignItems: 'center' }}><span style={mono}>{v}</span>
    <Button size="small" appearance="subtle" icon={<Copy />} aria-label="Copy" onClick={() => { navigator.clipboard?.writeText(v); notify('info', 'Copied', v) }} /></span>
}
const Pair = ({ k, children }: { k: string; children: React.ReactNode }) => <div style={{ minWidth: 0 }}><Text block style={muted}>{k}</Text><div style={{ overflowWrap: 'anywhere' }}>{children}</div></div>
const Title = ({ app, name }: { app: AppReg; name: string }) => <Text size={700} weight="semibold" block>{app.displayName} | {name}</Text>

function Overview({ app, info, go }: { app: AppReg; info?: Info; go: (b: string) => void }) {
  const expired = app.secrets.some(s => s.expires < nowSec())
  const spa = app.spaRedirectUris?.length ?? 0, pub = app.publicClientRedirectUris?.length ?? 0
  const active = app.state !== 'Deactivated'
  return (
    <div style={grid}>
      {expired && <MessageBar intent="error"><MessageBarBody>A certificate or secret has expired. <Link onClick={() => go('secrets')}>Create a new one →</Link></MessageBarBody></MessageBar>}
      <Text weight="semibold" size={400}>Essentials</Text>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(320px, 1fr))', columnGap: 48, rowGap: 14, borderBottom: `1px solid ${tokens.colorNeutralStroke2}`, paddingBottom: 12 }}>
        <Pair k="Display name"><Link onClick={() => go('branding')}>{app.displayName}</Link></Pair>
        <Pair k="Client credentials"><Link onClick={() => go('secrets')}>0 certificate, {app.secrets.length} secret{app.secrets.length === 1 ? '' : 's'}</Link></Pair>
        <Pair k="Application (client) ID"><Copyable v={app.appId} /></Pair>
        <Pair k="Redirect URIs"><Link onClick={() => go('authentication')}>{app.redirectUris.length} web, {spa} spa, {pub} public client</Link></Pair>
        <Pair k="Object ID"><Copyable v={app.id} /></Pair>
        <Pair k="Application ID URI">{app.identifierUris[0] ? <Link onClick={() => go('expose')}>{app.identifierUris[0]}</Link> : <Link onClick={() => go('expose')}>Add an Application ID URI</Link>}</Pair>
        <Pair k="Directory (tenant) ID"><Copyable v={info?.tenantId ?? ''} /></Pair>
        <Pair k="State"><span style={{ display: 'inline-flex', gap: 6, alignItems: 'center' }}>{active ? <CheckCircle2 size={16} color="#107c10" /> : <XCircle size={16} color="#d13438" />}{active ? 'Activated' : 'Deactivated'}</span></Pair>
        <Pair k="Supported account types"><Link onClick={() => go('branding')}>{AUDIENCE[app.signInAudience ?? 'AzureADMyOrg'] ?? app.signInAudience}</Link></Pair>
      </div>
      <MessageBar intent="info"><MessageBarBody>This is a local simulation of Microsoft Entra ID: use the Endpoints button for the authority, token and JWKS URLs. Tokens are real RS256 JWTs signed with a local key.</MessageBarBody></MessageBar>
    </div>
  )
}

function Quickstart({ app, info }: { app: AppReg; info?: Info }) {
  const code = `// MSAL Node / any OIDC library
const config = {
  auth: {
    clientId: "${app.appId}",
    authority: "${info?.authority ?? ''}",
    knownAuthorities: ["${(info?.authority ?? '').replace(/^https?:\/\//, '').split('/')[0]}"],
  },
};
// App Service Easy Auth: open your web app > Authentication and pick this registration.`
  return <div style={grid}><Title app={app} name="Quickstart" /><pre style={{ ...mono, fontSize: 12, background: tokens.colorNeutralBackground2, padding: 12, overflow: 'auto' }}>{code}</pre>
    <Text size={200} style={muted}>MSAL needs the local authority marked as known (http, not login.microsoftonline.com). Sign-in uses the user picker, no password.</Text></div>
}

function UriList({ title, hint, value, onChange }: { title: string; hint: string; value: string[]; onChange: (v: string[]) => void }) {
  return (
    <Card><div style={grid}>
      <Text weight="semibold" size={400}>{title}</Text><Text size={200} style={muted}>{hint}</Text>
      {value.map((u, i) => (
        <div key={i} style={{ display: 'flex', gap: 6 }}>
          <Input value={u} style={{ flex: 1 }} onChange={(_, d) => onChange(value.map((x, j) => (j === i ? d.value : x)))} />
          <Button icon={<Trash2 />} aria-label="Remove" onClick={() => onChange(value.filter((_, j) => j !== i))} />
        </div>
      ))}
      <Button icon={<Plus />} style={{ width: 140 }} onClick={() => onChange([...value, ''])}>Add URI</Button>
    </div></Card>
  )
}

function Authentication({ app, save }: { app: AppReg; save: (b: Record<string, unknown>) => void }) {
  const [web, setWeb] = useState(app.redirectUris), [spa, setSpa] = useState(app.spaRedirectUris ?? []), [pub, setPub] = useState(app.publicClientRedirectUris ?? [])
  const clean = (l: string[]) => l.map(s => s.trim()).filter(Boolean)
  return (
    <div style={grid}><Title app={app} name="Authentication" />
      <UriList title="Web" hint="Redirect URIs for web apps (authorization code flow). Easy Auth adds its callback here automatically." value={web} onChange={setWeb} />
      <UriList title="Single-page application" hint="Redirect URIs for SPAs (code flow with PKCE)." value={spa} onChange={setSpa} />
      <UriList title="Mobile and desktop applications" hint="Redirect URIs for public clients (custom schemes, http://localhost)." value={pub} onChange={setPub} />
      <Button appearance="primary" icon={<Save />} style={{ width: 120 }} onClick={() => save({ redirectUris: clean(web), spaRedirectUris: clean(spa), publicClientRedirectUris: clean(pub) })}>Save</Button>
    </div>
  )
}

function Secrets({ app }: { app: AppReg }) {
  const qc = useQueryClient()
  const [desc, setDesc] = useState(''), [months, setMonths] = useState('24'), [fresh, setFresh] = useState('')
  const refresh = () => qc.invalidateQueries({ queryKey: ['entra-apps'] })
  const add = useMutation({
    mutationFn: () => api<{ value: string }>(`/api/entra/apps/${app.appId}/secrets`, { method: 'POST', body: JSON.stringify({ description: desc, months: Number(months) }) }),
    onSuccess: (s) => { setFresh(s.value); setDesc(''); refresh() },
  })
  const del = useMutation({ mutationFn: (id: string) => api(`/api/entra/apps/${app.appId}/secrets/${id}`, { method: 'DELETE' }), onSuccess: refresh })
  return (
    <div style={grid}><Title app={app} name="Certificates & secrets" />
      <Text size={200} style={muted}>Client secrets are used by confidential clients (client credentials, code flow, Easy Auth). Certificates are not simulated.</Text>
      {fresh && <MessageBar intent="warning"><MessageBarBody>Copy the secret value now, it will not be shown again: <span style={mono}>{fresh}</span></MessageBarBody></MessageBar>}
      <Card><div style={{ display: 'flex', gap: 8, alignItems: 'end', flexWrap: 'wrap' }}>
        <Field label="Description"><Input value={desc} onChange={(_, d) => setDesc(d.value)} /></Field>
        <Field label="Expires"><Dropdown value={`${months} months`} selectedOptions={[months]} onOptionSelect={(_, d) => setMonths(d.optionValue ?? '24')} style={{ minWidth: 140 }}>
          {['6', '12', '24'].map(m => <Option key={m} value={m} text={`${m} months`}>{m} months (recommended: 6)</Option>)}
        </Dropdown></Field>
        <Button appearance="primary" icon={<Plus />} onClick={() => add.mutate()}>New client secret</Button>
      </div></Card>
      <Table aria-label="Client secrets">
        <TableHeader><TableRow><TableHeaderCell>Description</TableHeaderCell><TableHeaderCell>Expires</TableHeaderCell><TableHeaderCell>Value</TableHeaderCell><TableHeaderCell>Secret ID</TableHeaderCell><TableHeaderCell style={{ width: 48 }} /></TableRow></TableHeader>
        <TableBody>
          {app.secrets.map(s => (
            <TableRow key={s.keyId}>
              <TableCell>{s.description || '—'}</TableCell>
              <TableCell><span style={s.expires < nowSec() ? { color: tokens.colorPaletteRedForeground1 } : undefined}>{fmtDate(s.expires)}{s.expires < nowSec() ? ' (expired)' : ''}</span></TableCell>
              <TableCell><span style={mono}>{s.hint}*****</span></TableCell>
              <TableCell><span style={mono}>{s.keyId}</span></TableCell>
              <TableCell><Button size="small" appearance="subtle" icon={<Trash2 />} aria-label="Delete secret" onClick={() => del.mutate(s.keyId)} /></TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      {app.secrets.length === 0 && <Text style={muted}>No client secrets have been created for this application.</Text>}
    </div>
  )
}

function Expose({ app, save }: { app: AppReg; save: (b: Record<string, unknown>) => void }) {
  const [uri, setUri] = useState(app.identifierUris[0] ?? ''), [scopes, setScopes] = useState(app.scopes)
  return (
    <div style={grid}><Title app={app} name="Expose an API" />
      <Field label="Application ID URI" hint="Used as the audience resource: request scope <URI>/<scope> or <URI>/.default."><Input value={uri} onChange={(_, d) => setUri(d.value)} /></Field>
      <Text weight="semibold">Scopes defined by this API</Text>
      {scopes.map((s, i) => (
        <div key={i} style={{ display: 'flex', gap: 6, maxWidth: 520 }}>
          <Input value={s} style={{ flex: 1 }} onChange={(_, d) => setScopes(scopes.map((x, j) => (j === i ? d.value : x)))} />
          <Button icon={<Trash2 />} aria-label="Remove" onClick={() => setScopes(scopes.filter((_, j) => j !== i))} />
        </div>
      ))}
      <div style={{ display: 'flex', gap: 8 }}>
        <Button icon={<Plus />} onClick={() => setScopes([...scopes, ''])}>Add a scope</Button>
        <Button appearance="primary" icon={<Save />} onClick={() => save({ identifierUris: uri.trim() ? [uri.trim()] : [], scopes: scopes.map(s => s.trim()).filter(Boolean) })}>Save</Button>
      </div>
    </div>
  )
}

function Roles({ app, save }: { app: AppReg; save: (b: Record<string, unknown>) => void }) {
  const [roles, setRoles] = useState(app.appRoles.map(r => ({ ...r })))
  return (
    <div style={grid}><Title app={app} name="App roles" />
      <Text size={200} style={muted}>App roles appear in the <code>roles</code> claim of app-only (client credentials) tokens for this API.</Text>
      {roles.map((r, i) => (
        <div key={i} style={{ display: 'flex', gap: 6, maxWidth: 620 }}>
          <Input placeholder="Display name" value={r.displayName ?? ''} onChange={(_, d) => setRoles(roles.map((x, j) => (j === i ? { ...x, displayName: d.value } : x)))} />
          <Input placeholder="Value (e.g. Task.Read)" value={r.value} style={{ flex: 1 }} onChange={(_, d) => setRoles(roles.map((x, j) => (j === i ? { ...x, value: d.value, id: d.value } : x)))} />
          <Button icon={<Trash2 />} aria-label="Remove" onClick={() => setRoles(roles.filter((_, j) => j !== i))} />
        </div>
      ))}
      <div style={{ display: 'flex', gap: 8 }}>
        <Button icon={<Plus />} onClick={() => setRoles([...roles, { id: '', value: '', displayName: '' }])}>Create app role</Button>
        <Button appearance="primary" icon={<Save />} onClick={() => save({ appRoles: roles.filter(r => r.value.trim()) })}>Save</Button>
      </div>
    </div>
  )
}

function Branding({ app, save }: { app: AppReg; save: (b: Record<string, unknown>) => void }) {
  const [name, setName] = useState(app.displayName), [aud, setAud] = useState(app.signInAudience ?? 'AzureADMyOrg')
  return (
    <div style={{ ...grid, maxWidth: 640 }}><Title app={app} name="Branding & properties" />
      <Field label="Name"><Input value={name} onChange={(_, d) => setName(d.value)} /></Field>
      <Field label="Application (client) ID"><Input value={app.appId} readOnly /></Field>
      <Field label="Supported account types"><Dropdown value={AUDIENCE[aud]} selectedOptions={[aud]} onOptionSelect={(_, d) => setAud(d.optionValue ?? aud)}>
        {Object.entries(AUDIENCE).map(([k, v]) => <Option key={k} value={k}>{v}</Option>)}</Dropdown></Field>
      <Button appearance="primary" icon={<Save />} style={{ width: 120 }} disabled={!name.trim()} onClick={() => save({ displayName: name.trim(), signInAudience: aud })}>Save</Button>
    </div>
  )
}

function UsersLocal({ app, save }: { app: AppReg; save: (b: Record<string, unknown>) => void }) {
  const users = useQuery({ queryKey: ['entra-users'], queryFn: () => api<User[]>('/api/entra/users') })
  const sel = app.assignedUsers
  return (
    <div style={grid}><Title app={app} name="Users and groups (local)" />
      <Text size={200} style={muted}>Like "Assignment required" on an enterprise application: when nobody is selected everyone can sign in; otherwise only the selected users appear on the sign-in page.</Text>
      {(users.data ?? []).map(u => (
        <label key={u.oid} style={{ display: 'flex', gap: 8 }}>
          <input type="checkbox" checked={sel.includes(u.oid)} onChange={() => save({ assignedUsers: sel.includes(u.oid) ? sel.filter(x => x !== u.oid) : [...sel, u.oid] })} />
          {u.name} <span style={{ ...mono, ...muted }}>{u.upn}</span> {u.roles.length > 0 && <span style={muted}>({u.roles.join(', ')})</span>}
        </label>
      ))}
    </div>
  )
}

const NOT_SIMULATED: Record<string, string> = {
  integration: 'The integration assistant is not simulated.',
  diagnose: 'Diagnostics are not simulated locally.',
  token: 'Optional claims are not configurable: tokens always carry oid, tid, name, preferred_username, email, roles and groups.',
  permissions: 'API permissions and admin consent are not simulated: every registered client can request any scope (full access, as in the other local services).',
  owners: 'The local admin owns every registration (single local user).',
  rolesadmin: 'Directory roles are not simulated.',
  support: 'No support requests locally.',
}

export function AppRegistrationDetail() {
  const { appId } = useParams({ from: '/app-registrations/$appId' })
  const { blade } = useSearch({ from: '/app-registrations/$appId' })
  const nav = useNavigate()
  const qc = useQueryClient()
  const [open, setOpen] = useState<Record<string, boolean>>({ Manage: true })
  const [ep, setEp] = useState(false)
  useEffect(() => { addService({ to: '/app-registrations', title: 'App registrations', icon: 'app-registrations' }) }, [])
  const apps = useQuery({ queryKey: ['entra-apps', 'active'], queryFn: () => listApps(false) })
  const info = useQuery({ queryKey: ['entra-info'], queryFn: () => api<Info>('/api/entra/info') })
  const refresh = () => qc.invalidateQueries({ queryKey: ['entra-apps'] })
  const saveM = useMutation({ mutationFn: (b: Record<string, unknown>) => putApp(appId, b), onSuccess: () => { notify('success', 'Saved'); refresh() }, onError: (e: Error) => notify('error', 'Could not save', e.message) })
  const state = useMutation({ mutationFn: (a: 'activate' | 'deactivate') => api(`/api/entra/apps/${appId}/${a}`, { method: 'POST' }), onSuccess: refresh })
  const del = useMutation({ mutationFn: () => api(`/api/entra/apps/${appId}`, { method: 'DELETE' }), onSuccess: () => { notify('success', 'Application deleted', 'It can be restored under Deleted applications.'); refresh(); nav({ to: '/app-registrations' }) } })
  if (apps.isLoading) return <Loading />
  const app = apps.data?.find(a => a.appId === appId)
  if (!app) return <div style={{ padding: 24 }}><MessageBar intent="error"><MessageBarBody>Application not found. <RLink to="/app-registrations">Back to App registrations</RLink></MessageBarBody></MessageBar></div>
  const go = (b: string) => nav({ to: '/app-registrations/$appId', params: { appId }, search: { blade: b } })
  const cur = MENU.find(m => m.key === blade) ?? MENU[0]
  const save = (b: Record<string, unknown>) => saveM.mutate(b)
  const groups = [...new Set(MENU.map(m => m.group).filter(Boolean))] as string[]
  const item = (m: (typeof MENU)[number], indent = false) => (
    <Link key={m.key} onClick={() => go(m.key)} style={{ display: 'flex', alignItems: 'center', gap: 10, padding: `7px ${indent ? 28 : 16}px`, textDecoration: 'none', color: 'inherit', fontWeight: m.key === cur.key ? 600 : 400, background: m.key === cur.key ? tokens.colorNeutralBackground1Selected : undefined }}><MenuIcon k={m.key} />{m.title}</Link>
  )
  return (
    <div style={{ display: 'flex', height: '100%' }}>
      <aside style={{ width: 250, flexShrink: 0, borderRight: `1px solid ${tokens.colorNeutralStroke2}`, background: tokens.colorNeutralBackground1, overflow: 'auto', padding: '12px 0' }}>
        <div style={{ padding: '0 16px 12px', display: 'flex', gap: 8, alignItems: 'center' }}><ServiceIcon type="app-registrations" size={28} /><Text weight="semibold">{app.displayName}</Text></div>
        {MENU.filter(m => !m.group).map(m => item(m))}
        {groups.map(g => (
          <div key={g}>
            <div onClick={() => setOpen(o => ({ ...o, [g]: !o[g] }))} style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '7px 12px', cursor: 'pointer' }}>
              {open[g] ? <ChevronDown size={14} /> : <ChevronRight size={14} />}{g}
            </div>
            {open[g] && MENU.filter(m => m.group === g).map(m => item(m, true))}
          </div>
        ))}
      </aside>
      <section style={{ flex: 1, minWidth: 0, overflow: 'auto' }}>
        <div style={{ padding: '8px 16px 0', fontSize: 12 }}><RLink to="/">Home</RLink> › <RLink to="/app-registrations">App registrations</RLink></div>
        <div style={{ display: 'flex', gap: 4, padding: '8px 16px', borderBottom: `1px solid ${tokens.colorNeutralStroke2}`, flexWrap: 'wrap' }}>
          {app.state === 'Deactivated'
            ? <Button appearance="subtle" icon={<CheckCircle2 />} onClick={() => state.mutate('activate')}>Activate</Button>
            : <Button appearance="subtle" icon={<Slash />} onClick={() => state.mutate('deactivate')}>Deactivate</Button>}
          <Button appearance="subtle" icon={<Trash2 />} onClick={() => del.mutate()}>Delete</Button>
          <Button appearance="subtle" icon={<Globe />} onClick={() => setEp(true)}>Endpoints</Button>
        </div>
        <div style={{ padding: 24, ...grid }}>
          {cur.key === 'overview' && <><Text size={700} weight="semibold">{app.displayName}</Text><Overview app={app} info={info.data} go={go} /></>}
          {cur.key === 'quickstart' && <Quickstart app={app} info={info.data} />}
          {cur.key === 'branding' && <Branding app={app} save={save} />}
          {cur.key === 'authentication' && <Authentication key={app.appId + JSON.stringify(app.redirectUris)} app={app} save={save} />}
          {cur.key === 'secrets' && <Secrets app={app} />}
          {cur.key === 'expose' && <Expose key={app.appId} app={app} save={save} />}
          {cur.key === 'roles' && <Roles key={app.appId} app={app} save={save} />}
          {cur.key === 'users' && <UsersLocal app={app} save={save} />}
          {cur.key === 'manifest' && <><Title app={app} name="Manifest" /><pre style={{ ...mono, fontSize: 12, overflow: 'auto', background: tokens.colorNeutralBackground2, padding: 12 }}>{JSON.stringify(app, null, 2)}</pre></>}
          {NOT_SIMULATED[cur.key] && <><Title app={app} name={cur.title} /><MessageBar><MessageBarBody>{NOT_SIMULATED[cur.key]}</MessageBarBody></MessageBar></>}
        </div>
      </section>
      <EndpointsDialog open={ep} onClose={() => setEp(false)} />
    </div>
  )
}
