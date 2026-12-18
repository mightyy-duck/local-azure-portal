import { useState } from 'react'
import { useNavigate } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Checkbox, Dropdown, Field, Input, Link, MessageBar, MessageBarBody, Option, OverlayDrawer, DrawerBody, DrawerHeader, DrawerHeaderTitle,
  Radio, RadioGroup, Tab, TabList, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow, Text, tokens,
} from '@fluentui/react-components'
import { ExternalLink, Plus, RefreshCw, Trash2, X } from 'lucide-react'
import { api, parseId, type Resource } from '../api'
import { notify } from '../events'
import { joinImage, parseImage, type ParsedImage } from './webapp'

const SUB = '00000000-0000-0000-0000-000000000001'

/** Deployment Center: the app's main container (image, tag, port, startup command), like App Service's container settings. */
export default function WebAppDeploy({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const nav = useNavigate()
  const [tab, setTab] = useState('containers')
  const [edit, setEdit] = useState(false)
  const regs = useQuery({
    queryKey: ['registries-all'],
    queryFn: async () => {
      const all = await api<{ value: { id: string; name: string; type: string; properties: { loginServer?: string } }[] }>(`/subscriptions/${SUB}/resources`)
      return all.value.filter(x => x.type.toLowerCase() === 'microsoft.containerregistry/registries' && x.properties.loginServer)
    },
  })
  const loginServers = (regs.data ?? []).map(x => x.properties.loginServer as string)
  const image = String(r.properties.image ?? '')
  const port = Number(r.properties.appPort ?? 80)
  const startup = String(r.properties.startupCommand ?? '')
  const cur = parseImage(image, loginServers)
  const p = parseId(r.id)
  const url = `http://${String(r.properties.defaultHostName ?? '')}`
  const goLogs = () => nav({ to: '/resource/$rg/$ns/$rtype/$name', params: { rg: p.rg, ns: p.ns, rtype: p.rtype, name: p.name }, search: { blade: 'logstream' } })

  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12 }}>
      <TabList selectedValue={tab} onTabSelect={(_, d) => setTab(String(d.value))}>
        <Tab value="containers">Containers</Tab><Tab value="logs">Logs</Tab><Tab value="ftps">FTPS Credentials</Tab>
      </TabList>
      {tab === 'logs' && <MessageBar><MessageBarBody>Deployment logs are the container logs: <Link onClick={goLogs}>open Log stream</Link>.</MessageBarBody></MessageBar>}
      {tab === 'ftps' && <MessageBar><MessageBarBody>FTPS credentials are not simulated. Deploy by pushing an image to a Container registry, then edit the main container.</MessageBarBody></MessageBar>}
      {tab === 'containers' && (
        <>
          <Text>Configure a main container. Sidecar containers are not simulated locally.</Text>
          <div style={{ display: 'grid', gridTemplateColumns: 'minmax(220px, 320px) 1fr', gap: 10, alignItems: 'center', maxWidth: 760 }}>
            <Text>Pull image over virtual network</Text><Checkbox disabled label="" aria-label="Pull image over virtual network" />
            <Text>Continuous deployment for the main container</Text>
            <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Not simulated: after a new <code>docker push</code> of the same tag, press Restart to pull it again.</Text>
          </div>
          <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
            <Button appearance="subtle" icon={<RefreshCw />} onClick={() => { regs.refetch(); qc.invalidateQueries({ queryKey: ['resource'] }) }}>Refresh</Button>
            <Button appearance="subtle" icon={<Plus />} disabled title="Sidecars are not simulated">Add</Button>
            <Button appearance="subtle" icon={<Trash2 />} disabled>Delete</Button>
            <Button appearance="subtle" icon={<ExternalLink />} onClick={() => window.open(url, '_blank')}>Browse</Button>
          </div>
          <Table aria-label="Containers">
            <TableHeader><TableRow>
              <TableHeaderCell>Name</TableHeaderCell><TableHeaderCell>Type</TableHeaderCell><TableHeaderCell>Source</TableHeaderCell>
              <TableHeaderCell>Image</TableHeaderCell><TableHeaderCell>Tag</TableHeaderCell><TableHeaderCell>Port</TableHeaderCell><TableHeaderCell>Logs</TableHeaderCell>
            </TableRow></TableHeader>
            <TableBody>
              <TableRow>
                <TableCell><Link onClick={() => setEdit(true)}>main</Link></TableCell>
                <TableCell>Main</TableCell>
                <TableCell>{cur.source === 'acr' ? 'Azure Container Registry' : 'Other container registries'}</TableCell>
                <TableCell><span style={{ overflowWrap: 'anywhere' }}>{cur.image}</span></TableCell>
                <TableCell>{cur.tag}</TableCell>
                <TableCell>{port}</TableCell>
                <TableCell><Link onClick={goLogs}>View logs</Link></TableCell>
              </TableRow>
            </TableBody>
          </Table>
        </>
      )}
      {edit && <EditContainer r={r} loginServers={loginServers} regNames={Object.fromEntries((regs.data ?? []).map(x => [x.properties.loginServer as string, x.name]))}
        initial={cur} port={port} startup={startup} onClose={() => setEdit(false)} />}
    </div>
  )
}

function EditContainer({ r, loginServers, regNames, initial, port, startup, onClose }: {
  r: Resource; loginServers: string[]; regNames: Record<string, string>; initial: ParsedImage; port: number; startup: string; onClose: () => void
}) {
  const qc = useQueryClient()
  const [p, setP] = useState<ParsedImage>(initial)
  const [portS, setPortS] = useState(String(port))
  const [cmd, setCmd] = useState(startup)
  const full = joinImage(p)
  const portOk = /^\d+$/.test(portS) && +portS > 0 && +portS <= 65535
  const ok = p.image.trim() !== '' && p.tag.trim() !== '' && portOk && (p.source !== 'acr' || p.registry !== '')
  const save = useMutation({
    mutationFn: () => api(`${r.id}/configure`, { method: 'POST', body: JSON.stringify({ image: full, port: Number(portS), startupCommand: cmd }) }),
    onSuccess: () => { notify('success', 'Container updated', 'Pulled the image and restarted the app.'); qc.invalidateQueries({ queryKey: ['resource'] }); onClose() },
    onError: (e: Error) => notify('error', 'Could not update the container', e.message),
  })
  return (
    <OverlayDrawer open position="end" size="medium" onOpenChange={(_, d) => !d.open && onClose()}>
      <DrawerHeader>
        <DrawerHeaderTitle action={<Button appearance="subtle" aria-label="Close" icon={<X />} onClick={onClose} />}>Edit container</DrawerHeaderTitle>
      </DrawerHeader>
      <DrawerBody>
        <div style={{ display: 'grid', gap: 14, paddingBottom: 16 }}>
          <Text>Pull container images from a Container registry in this portal, or any registry the Docker host can reach. The app is redeployed when you apply.</Text>
          <div style={{ display: 'grid', gridTemplateColumns: '120px 1fr', gap: 6 }}><Text style={{ color: tokens.colorNeutralForeground3 }}>Name</Text><Text>main</Text><Text style={{ color: tokens.colorNeutralForeground3 }}>Type</Text><Text>Main</Text></div>
          <Field label="Image source" required>
            <RadioGroup value={p.source} onChange={(_, d) => setP({ ...p, source: d.value as ParsedImage['source'], registry: d.value === 'acr' ? (loginServers[0] ?? '') : '' })}>
              <Radio value="acr" label="Azure Container Registry" /><Radio value="other" label="Other container registries" />
            </RadioGroup>
          </Field>
          {p.source === 'acr' && (
            <>
              <Field label="Registry" required validationMessage={loginServers.length === 0 ? 'No Container registry yet. Create one first, or choose Other container registries.' : undefined}>
                <Dropdown value={p.registry ? `${regNames[p.registry] ?? p.registry} (${p.registry})` : ''} selectedOptions={p.registry ? [p.registry] : []} onOptionSelect={(_, d) => setP({ ...p, registry: d.optionValue ?? '' })}>
                  {loginServers.map(l => <Option key={l} value={l} text={`${regNames[l] ?? l} (${l})`}>{regNames[l] ?? l} ({l})</Option>)}
                </Dropdown>
              </Field>
              <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Authentication: portal registries are fully open (no identity or admin credentials needed).</Text>
            </>
          )}
          <Field label="Image" required hint={p.source === 'acr' ? 'Repository inside the registry, e.g. bun/hello' : 'e.g. docker.io/library/nginx or localhost:5000/app'}>
            <Input value={p.image} onChange={(_, d) => setP({ ...p, image: d.value.trim() })} />
          </Field>
          <Field label="Image tag" required><Input value={p.tag} onChange={(_, d) => setP({ ...p, tag: d.value.trim() })} /></Field>
          <Field label="Port" validationMessage={portOk ? undefined : 'Enter a port from 1 to 65535'}><Input value={portS} onChange={(_, d) => setPortS(d.value)} /></Field>
          <Field label="Startup command" hint="Optional. Run with sh -c instead of the image's default command."><Input value={cmd} onChange={(_, d) => setCmd(d.value)} /></Field>
          <Text size={200}>Will run: <code style={{ overflowWrap: 'anywhere' }}>{full}</code></Text>
          <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Environment variables for the main container are on the Environment variables page.</Text>
        </div>
      </DrawerBody>
      <div style={{ display: 'flex', gap: 8, padding: 16, borderTop: `1px solid ${tokens.colorNeutralStroke2}` }}>
        <Button appearance="primary" disabled={!ok || save.isPending} onClick={() => save.mutate()}>{save.isPending ? 'Pulling and restarting…' : 'Apply'}</Button>
        <Button onClick={onClose}>Discard</Button>
      </div>
    </OverlayDrawer>
  )
}
