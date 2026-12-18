import { useEffect, useState } from 'react'
import { Link as RLink, useNavigate } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, DialogTrigger, Field, Input, Link, MessageBar, MessageBarBody,
  Tab, TabList, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, tokens,
} from '@fluentui/react-components'
import { Download, Globe, Plus, RefreshCw, Search, Undo2, Trash2 } from 'lucide-react'
import { api } from '../api'
import { notify } from '../events'
import { Loading } from '../ui'
import { addService } from '../recents'
import { AUDIENCE, avatarColor, fmtDate, listApps, secretStatus, type AppReg, type Info, endpoints } from './entra'

const muted = { color: tokens.colorNeutralForeground3 }
const mono = { fontFamily: 'ui-monospace, Consolas, monospace' }

export function EndpointsDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const info = useQuery({ queryKey: ['entra-info'], queryFn: () => api<Info>('/api/entra/info') })
  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && onClose()}>
      <DialogSurface style={{ maxWidth: 760 }}><DialogBody>
        <DialogTitle>Endpoints</DialogTitle>
        <DialogContent style={{ display: 'grid', gap: 10 }}>
          {info.data && endpoints(info.data).map(([k, v]) => (
            <div key={k}><Text weight="semibold" block>{k}</Text><span style={{ ...mono, overflowWrap: 'anywhere' }}>{v}</span></div>
          ))}
          <Text size={200} style={muted}>Local Entra ID simulation (single tenant {info.data?.tenantId}). Use these in MSAL, Easy Auth or any OIDC library.</Text>
        </DialogContent>
        <DialogActions><DialogTrigger disableButtonEnhancement><Button>Close</Button></DialogTrigger></DialogActions>
      </DialogBody></DialogSurface>
    </Dialog>
  )
}

function NewRegistration({ open, onClose }: { open: boolean; onClose: () => void }) {
  const nav = useNavigate()
  const qc = useQueryClient()
  const [name, setName] = useState('')
  const [uri, setUri] = useState('')
  const create = useMutation({
    mutationFn: () => api<AppReg>('/api/entra/apps', { method: 'POST', body: JSON.stringify({ displayName: name, redirectUris: uri.split(/[\s,]+/).filter(Boolean) }) }),
    onSuccess: (a) => { qc.invalidateQueries({ queryKey: ['entra-apps'] }); setName(''); setUri(''); onClose(); nav({ to: '/app-registrations/$appId', params: { appId: a.appId }, search: { blade: 'overview' } }) },
    onError: (e: Error) => notify('error', 'Could not register the application', e.message),
  })
  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && onClose()}>
      <DialogSurface><DialogBody>
        <DialogTitle>Register an application</DialogTitle>
        <DialogContent style={{ display: 'grid', gap: 12 }}>
          <Field label="Name" required hint="The user-facing display name for this application."><Input value={name} onChange={(_, d) => setName(d.value)} /></Field>
          <Field label="Supported account types"><Input value={AUDIENCE.AzureADMyOrg} readOnly /></Field>
          <Field label="Redirect URI (optional)" hint="Web platform, e.g. http://localhost:3000/callback. You can add more later under Authentication."><Input value={uri} onChange={(_, d) => setUri(d.value)} /></Field>
        </DialogContent>
        <DialogActions>
          <Button onClick={onClose}>Cancel</Button>
          <Button appearance="primary" disabled={!name.trim() || create.isPending} onClick={() => create.mutate()}>Register</Button>
        </DialogActions>
      </DialogBody></DialogSurface>
    </Dialog>
  )
}

export function AppRegistrations() {
  const qc = useQueryClient()
  const [tab, setTab] = useState('all')
  const [filter, setFilter] = useState('')
  const [showNew, setShowNew] = useState(false)
  const [showEp, setShowEp] = useState(false)
  const [banner, setBanner] = useState(true)
  useEffect(() => { addService({ to: '/app-registrations', title: 'App registrations', icon: 'app-registrations' }) }, [])
  const apps = useQuery({ queryKey: ['entra-apps', 'active'], queryFn: () => listApps(false) })
  const deleted = useQuery({ queryKey: ['entra-apps', 'deleted'], queryFn: () => listApps(true) })
  const refresh = () => qc.invalidateQueries({ queryKey: ['entra-apps'] })
  const restore = useMutation({ mutationFn: (id: string) => api(`/api/entra/apps/${id}/restore`, { method: 'POST' }), onSuccess: () => { notify('success', 'Application restored'); refresh() } })
  const purge = useMutation({ mutationFn: (id: string) => api(`/api/entra/apps/${id}?permanent=true`, { method: 'DELETE' }), onSuccess: () => { notify('success', 'Application permanently deleted'); refresh() } })
  if (apps.isLoading) return <Loading />
  const active = apps.data ?? []
  // single local user owns everything: "Owned" = "All"
  const list: AppReg[] = tab === 'deleted' ? (deleted.data ?? []) : tab === 'deactivated' ? active.filter(a => a.state === 'Deactivated') : active
  const rows = list.filter(a => (a.displayName + a.appId).toLowerCase().includes(filter.toLowerCase()))
  const download = () => {
    const csv = ['Display name,Application (client) ID,Created on,Certificates & secrets', ...rows.map(a => [a.displayName, a.appId, fmtDate(a.createdDateTime), secretStatus(a)].join(','))].join('\n')
    const url = URL.createObjectURL(new Blob([csv], { type: 'text/csv' }))
    Object.assign(document.createElement('a'), { href: url, download: 'app-registrations.csv' }).click()
    URL.revokeObjectURL(url)
  }
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12, padding: 24 }}>
      <div style={{ fontSize: 12 }}><RLink to="/">Home</RLink></div>
      <Text size={800} weight="semibold">App registrations</Text>
      <div style={{ display: 'flex', gap: 4, borderBottom: `1px solid ${tokens.colorNeutralStroke2}`, paddingBottom: 8, flexWrap: 'wrap' }}>
        <Button appearance="subtle" icon={<Plus />} onClick={() => setShowNew(true)}>New registration</Button>
        <Button appearance="subtle" icon={<Globe />} onClick={() => setShowEp(true)}>Endpoints</Button>
        <Button appearance="subtle" icon={<RefreshCw />} onClick={refresh}>Refresh</Button>
        <Button appearance="subtle" icon={<Download />} onClick={download}>Download</Button>
      </div>
      {banner && (
        <MessageBar intent="info"><MessageBarBody>
          Local identity provider: tokens and claims look like Microsoft Entra ID v2.0, but nothing here is secure and there is one local tenant.
          {' '}<Link onClick={() => setBanner(false)}>Dismiss</Link>
        </MessageBarBody></MessageBar>
      )}
      <TabList selectedValue={tab} onTabSelect={(_, d) => setTab(String(d.value))}>
        <Tab value="all">All applications</Tab><Tab value="owned">Owned applications</Tab>
        <Tab value="deleted">Deleted applications</Tab><Tab value="deactivated">Deactivated applications</Tab>
      </TabList>
      <Input contentBefore={<Search size={14} />} placeholder="Start typing a display name or application (client) ID to filter these r..." value={filter} onChange={(_, d) => setFilter(d.value)} style={{ maxWidth: 640 }} />
      <Text>{rows.length} applications found</Text>
      <Table aria-label="Applications">
        <TableHeader><TableRow>
          <TableHeaderCell>Display name</TableHeaderCell><TableHeaderCell>Application (client) ID</TableHeaderCell>
          <TableHeaderCell>Created on</TableHeaderCell><TableHeaderCell>{tab === 'deleted' ? 'Actions' : 'Certificates & secrets'}</TableHeaderCell>
        </TableRow></TableHeader>
        <TableBody>
          {rows.map(a => {
            const st = secretStatus(a)
            return (
              <TableRow key={a.appId}>
                <TableCell>
                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 10 }}>
                    <span style={{ width: 30, height: 30, background: avatarColor(a.displayName), color: '#fff', display: 'inline-grid', placeItems: 'center', fontSize: 12 }}>{a.displayName[0]?.toUpperCase()}</span>
                    {tab === 'deleted' ? a.displayName : <RLink to="/app-registrations/$appId" params={{ appId: a.appId }} search={{ blade: 'overview' }}>{a.displayName}</RLink>}
                  </span>
                </TableCell>
                <TableCell><span style={mono}>{a.appId}</span></TableCell>
                <TableCell>{fmtDate(a.createdDateTime)}</TableCell>
                <TableCell>
                  {tab === 'deleted' ? (
                    <span style={{ display: 'flex', gap: 6 }}>
                      <Button size="small" icon={<Undo2 />} onClick={() => restore.mutate(a.appId)}>Restore</Button>
                      <Button size="small" icon={<Trash2 />} onClick={() => purge.mutate(a.appId)}>Delete permanently</Button>
                    </span>
                  ) : st === 'Expired' ? <span style={{ color: tokens.colorPaletteRedForeground1 }}>● Expired</span>
                    : st === 'Current' ? <span style={{ color: tokens.colorPaletteGreenForeground1 }}>● Current</span> : '—'}
                </TableCell>
              </TableRow>
            )
          })}
        </TableBody>
      </Table>
      <NewRegistration open={showNew} onClose={() => setShowNew(false)} />
      <EndpointsDialog open={showEp} onClose={() => setShowEp(false)} />
    </div>
  )
}
