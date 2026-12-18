import { useState } from 'react'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import {
  Button, Input, Link, Menu, MenuItem, MenuList, MenuPopover, MenuTrigger, MessageBar, MessageBarBody, Table, TableBody, TableCell,
  TableHeader, TableHeaderCell, TableRow, Text, tokens,
} from '@fluentui/react-components'
import { Copy, MoreHorizontal, RefreshCw, Search, Trash2 } from 'lucide-react'
import { api, dataCall, type Resource } from '../api'
import { notify } from '../events'

interface Repo { name: string; tags: string[] }
interface Tag { name: string; digest: string; created?: string; sizeBytes: number; os?: string; architecture?: string }
interface RepoInfo { name: string; tagCount: number; manifestCount: number; lastUpdated?: string; tags: Tag[] }

const when = (s?: string) => (s ? new Date(s).toLocaleString() : '—')
const mono = { fontFamily: 'ui-monospace, Consolas, monospace' }
const muted = { color: tokens.colorNeutralForeground3 }
const toolbar = { display: 'flex', gap: 8, borderBottom: `1px solid ${tokens.colorNeutralStroke2}`, paddingBottom: 8 }
const filterBox = { maxWidth: 640, width: '100%' }

function Essentials({ rows }: { rows: [string, React.ReactNode][] }) {
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr) minmax(0, 1fr)', columnGap: 48, rowGap: 6, borderBottom: `1px solid ${tokens.colorNeutralStroke2}`, paddingBottom: 12 }}>
      {rows.map(([k, v]) => <div key={k} style={{ display: 'flex', gap: 12 }}><span style={{ ...muted, width: 130, flexShrink: 0 }}>{k}</span><span>: {v}</span></div>)}
    </div>
  )
}

function RowMenu({ onDelete }: { onDelete: () => void }) {
  return (
    <Menu>
      <MenuTrigger disableButtonEnhancement><Button size="small" appearance="subtle" icon={<MoreHorizontal />} aria-label="More actions" /></MenuTrigger>
      <MenuPopover><MenuList><MenuItem icon={<Trash2 />} onClick={onDelete}>Delete</MenuItem></MenuList></MenuPopover>
    </Menu>
  )
}

function TagDetail({ r, repo, tag, onClose }: { r: Resource; repo: string; tag: Tag; onClose: () => void }) {
  const login = (r.properties.loginServer as string) ?? ''
  const pull = `docker pull ${login}/${repo}:${tag.name}`
  const m = useQuery({ queryKey: ['registry-manifest', r.id, repo, tag.name], queryFn: () => dataCall<{ manifest: unknown }>(r, `manifest?repo=${encodeURIComponent(repo)}&tag=${encodeURIComponent(tag.name)}`) })
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <Text size={600} weight="semibold">{tag.name}</Text><Text style={muted}>Tag</Text>
        <Button style={{ marginLeft: 'auto' }} onClick={onClose}>Close</Button>
      </div>
      <Essentials rows={[
        ['Repository', repo], ['Tag', tag.name], ['Digest', <span style={{ ...mono, overflowWrap: 'anywhere' }}>{tag.digest}</span>],
        ['Last modified', when(tag.created)], ['Platform', [tag.os, tag.architecture].filter(Boolean).join('/') || '—'],
        ['Size', `${(tag.sizeBytes / 1048576).toFixed(1)} MB`],
      ]} />
      <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
        <span style={mono}>{pull}</span>
        <Button size="small" appearance="subtle" icon={<Copy />} aria-label="Copy pull command" onClick={() => { navigator.clipboard?.writeText(pull); notify('info', 'Copied', pull) }} />
      </div>
      <Text weight="semibold">Manifest</Text>
      <pre style={{ margin: 0, fontSize: 12, overflow: 'auto', maxHeight: 360, background: tokens.colorNeutralBackground2, padding: 12 }}>{JSON.stringify(m.data?.manifest ?? {}, null, 2)}</pre>
    </div>
  )
}

function RepoPage({ r, name, onBack }: { r: Resource; name: string; onBack: () => void }) {
  const qc = useQueryClient()
  const [filter, setFilter] = useState('')
  const [open, setOpen] = useState<Tag | null>(null)
  const key = ['registry-repo', r.id, name]
  const info = useQuery({ queryKey: key, queryFn: () => dataCall<RepoInfo>(r, `repository?name=${encodeURIComponent(name)}`) })
  const refresh = () => { qc.invalidateQueries({ queryKey: key }); qc.invalidateQueries({ queryKey: ['registry-repos', r.id] }) }
  const delTag = useMutation({
    mutationFn: (tag: string) => api(`${r.id}/data/tag?repo=${encodeURIComponent(name)}&tag=${encodeURIComponent(tag)}`, { method: 'DELETE' }),
    onSuccess: () => { notify('success', 'Tag deleted'); refresh() }, onError: (e: Error) => notify('error', 'Could not delete tag', e.message),
  })
  const delRepo = useMutation({
    mutationFn: () => api(`${r.id}/data/repository?name=${encodeURIComponent(name)}`, { method: 'DELETE' }),
    onSuccess: () => { notify('success', 'Repository deleted', name); refresh(); onBack() }, onError: (e: Error) => notify('error', 'Could not delete repository', e.message),
  })
  const d = info.data
  if (open) return <TagDetail r={r} repo={name} tag={open} onClose={() => setOpen(null)} />
  const tags = (d?.tags ?? []).filter(t => t.name.toLowerCase().includes(filter.toLowerCase()))
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12 }}>
      <div style={{ fontSize: 12 }}><Link onClick={onBack}>Repositories</Link> › {name}</div>
      <div><Text size={700} weight="semibold" block>{name}</Text><Text style={muted}>Repository</Text></div>
      <div style={toolbar}>
        <Button appearance="subtle" icon={<RefreshCw />} onClick={refresh}>Refresh</Button>
        <Button appearance="subtle" icon={<Trash2 />} disabled={delRepo.isPending} onClick={() => delRepo.mutate()}>Delete repository</Button>
      </div>
      <Essentials rows={[
        ['Repository', name], ['Tag count', d?.tagCount ?? '—'],
        ['Last updated date', when(d?.lastUpdated)], ['Manifest count', d?.manifestCount ?? '—'],
      ]} />
      <Input contentBefore={<Search size={14} />} placeholder="Search to filter tags ..." value={filter} onChange={(_, v) => setFilter(v.value)} style={filterBox} />
      <Table aria-label="Tags">
        <TableHeader><TableRow>
          <TableHeaderCell>Tags</TableHeaderCell><TableHeaderCell>Digest</TableHeaderCell><TableHeaderCell>Last modified</TableHeaderCell><TableHeaderCell style={{ width: 48 }} />
        </TableRow></TableHeader>
        <TableBody>
          {tags.map(t => (
            <TableRow key={t.name}>
              <TableCell><Link onClick={() => setOpen(t)}>{t.name}</Link></TableCell>
              <TableCell><span title={t.digest} style={{ ...mono, display: 'block', maxWidth: 380, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{t.digest}</span></TableCell>
              <TableCell>{when(t.created)}</TableCell>
              <TableCell><RowMenu onDelete={() => delTag.mutate(t.name)} /></TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      {info.isSuccess && tags.length === 0 && <Text style={muted}>No tags.</Text>}
    </div>
  )
}

export default function RegistryRepos({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const [filter, setFilter] = useState('')
  const [repo, setRepo] = useState<string | null>(null)
  const key = ['registry-repos', r.id]
  const repos = useQuery({ queryKey: key, queryFn: () => dataCall<{ repositories: Repo[] }>(r, 'repositories') })
  const delRepo = useMutation({
    mutationFn: (name: string) => api(`${r.id}/data/repository?name=${encodeURIComponent(name)}`, { method: 'DELETE' }),
    onSuccess: () => { notify('success', 'Repository deleted'); qc.invalidateQueries({ queryKey: key }) }, onError: (e: Error) => notify('error', 'Could not delete repository', e.message),
  })
  if (repo) return <RepoPage r={r} name={repo} onBack={() => setRepo(null)} />
  const list = (repos.data?.repositories ?? []).filter(x => x.tags.length > 0 && x.name.toLowerCase().includes(filter.toLowerCase()))
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12 }}>
      <div><Text size={700} weight="semibold">{r.name} | Repositories</Text><br /><Text style={muted}>Container registry</Text></div>
      <div style={toolbar}><Button appearance="subtle" icon={<RefreshCw />} onClick={() => repos.refetch()}>Refresh</Button></div>
      {repos.isError && <MessageBar intent="error"><MessageBarBody>{(repos.error as Error).message}</MessageBarBody></MessageBar>}
      <Input contentBefore={<Search size={14} />} placeholder="Search to filter repositories ..." value={filter} onChange={(_, v) => setFilter(v.value)} style={filterBox} />
      <Table aria-label="Repositories">
        <TableHeader><TableRow>
          <TableHeaderCell>Repositories</TableHeaderCell><TableHeaderCell>Tags</TableHeaderCell><TableHeaderCell>Cache Rule</TableHeaderCell><TableHeaderCell>Artifact streaming</TableHeaderCell><TableHeaderCell style={{ width: 48 }} />
        </TableRow></TableHeader>
        <TableBody>
          {list.map(x => (
            <TableRow key={x.name}>
              <TableCell><Link onClick={() => setRepo(x.name)}>{x.name}</Link></TableCell>
              <TableCell>{x.tags.length}</TableCell>
              <TableCell />
              <TableCell><span style={muted}>⊖ Inactive</span></TableCell>
              <TableCell><RowMenu onDelete={() => delRepo.mutate(x.name)} /></TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      {repos.isSuccess && list.length === 0 && <Text style={muted}>No repositories. Push an image: see Quick start.</Text>}
    </div>
  )
}
