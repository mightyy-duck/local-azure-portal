import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { useNavigate } from '@tanstack/react-router'
import { useQuery } from '@tanstack/react-query'
import { Button, makeStyles, Text, tokens } from '@fluentui/react-components'
import { History, Search, X } from 'lucide-react'
import { apis, parseId } from './api'
import { serviceLink, useServices } from './services'
import { ServiceIcon } from './icons'
import { friendlyType } from './ui'
import { addHistory, addResource, addService, clearHistory, history, recentResources, recentServices, type RecentService } from './recents'

const useStyles = makeStyles({
  box: { position: 'relative', flex: 1, maxWidth: '640px', marginLeft: '12px' },
  input: { width: '100%', height: '34px', padding: '0 34px 0 36px', background: tokens.colorNeutralBackground3, color: tokens.colorNeutralForeground1, border: `1px solid ${tokens.colorNeutralStroke1}`, borderRadius: '4px', fontSize: '14px', boxSizing: 'border-box', ':focus': { outline: `2px solid ${tokens.colorBrandStroke1}` } },
  pop: { position: 'absolute', top: '38px', left: 0, right: 0, zIndex: 50, background: tokens.colorNeutralBackground1, color: tokens.colorNeutralForeground1, border: `1px solid ${tokens.colorNeutralStroke1}`, borderRadius: '4px', boxShadow: tokens.shadow16, padding: '12px 16px', maxHeight: 'calc(100vh - 80px)', overflow: 'auto' },
  row: { display: 'flex', alignItems: 'center', gap: '10px', padding: '7px 4px', cursor: 'pointer', borderRadius: '4px', ':hover': { background: tokens.colorNeutralBackground1Hover } },
  tiles: { display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: '8px' },
  tile: { display: 'flex', flexDirection: 'column', alignItems: 'center', gap: '6px', padding: '8px 4px', cursor: 'pointer', textAlign: 'center', borderRadius: '4px', fontSize: '13px', ':hover': { background: tokens.colorNeutralBackground1Hover } },
  head: { display: 'flex', justifyContent: 'space-between', alignItems: 'center', margin: '4px 0' },
})

/** Pages that are searchable as "services" next to the catalog entries. */
const PAGES: RecentService[] = [
  { to: '/app-registrations', title: 'App registrations', icon: 'app-registrations' },
  { to: '/groups', title: 'Resource groups', icon: 'resourcegroup' },
  { to: '/resources', title: 'All resources', icon: 'subscription' },
  { to: '/activity', title: 'Activity log', icon: 'subscription' },
  { to: '/traffic', title: 'Traffic shaper', icon: 'subscription' },
  { to: '/environment', title: 'Environment', icon: 'subscription' },
]

function useRecents() {
  const sub = (cb: () => void) => { window.addEventListener('recents-changed', cb); return () => window.removeEventListener('recents-changed', cb) }
  const key = () => [localStorage.getItem('search-history'), localStorage.getItem('recent-services'), localStorage.getItem('recent-resources')].join('|')
  useSyncExternalStore(sub, key)
  return { hist: history(), services: recentServices(), resources: recentResources() }
}

export function GlobalSearch() {
  const s = useStyles()
  const nav = useNavigate()
  const [q, setQ] = useState('')
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLInputElement>(null)
  const wrap = useRef<HTMLDivElement>(null)
  const { hist, services, resources: recent } = useRecents()
  const catalog = useServices()
  const all = useQuery({ queryKey: ['resources'], queryFn: apis.resources, enabled: open })
  const groups = useQuery({ queryKey: ['groups'], queryFn: apis.groups, enabled: open })

  // G then / focuses the search box (like the portal's G+/)
  useEffect(() => {
    let g = 0
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement
      if (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable) return
      if (e.key.toLowerCase() === 'g') g = Date.now()
      else if (e.key === '/' && Date.now() - g < 1000) { e.preventDefault(); ref.current?.focus() }
    }
    window.addEventListener('keydown', onKey)
    const onDown = (e: MouseEvent) => { if (!wrap.current?.contains(e.target as Node)) setOpen(false) }
    window.addEventListener('mousedown', onDown)
    return () => { window.removeEventListener('keydown', onKey); window.removeEventListener('mousedown', onDown) }
  }, [])

  const serviceList: RecentService[] = [
    ...(catalog.data ?? []).map(c => { const l = serviceLink(c); return { to: l.to, params: l.params, search: l.search, title: c.title, icon: c.icon } }),
    ...PAGES,
  ]
  const term = q.trim().toLowerCase()
  const goService = (sv: RecentService) => { addService(sv); setOpen(false); setQ(''); nav({ to: sv.to, params: sv.params, search: sv.search } as never) }
  const goResource = (id: string, name: string, type: string) => {
    addResource({ id, name, type }); setOpen(false); setQ('')
    const p = parseId(id)
    nav({ to: '/resource/$rg/$ns/$rtype/$name', params: { rg: p.rg, ns: p.ns, rtype: p.rtype, name: p.name }, search: { blade: 'overview' } })
  }
  const submit = (text: string) => { addHistory(text); setQ(text); setOpen(false); nav({ to: '/resources', search: { q: text } }) }

  const svMatch = term ? serviceList.filter(x => x.title.toLowerCase().includes(term)) : []
  const res = term ? (all.data ?? []).filter(r => (r.name + ' ' + friendlyType(r.type)).toLowerCase().includes(term)).slice(0, 8) : []
  const grps = term ? (groups.data ?? []).filter(g => g.name.toLowerCase().includes(term)).slice(0, 5) : []

  return (
    <div className={s.box} ref={wrap}>
      <Search size={16} style={{ position: 'absolute', left: 10, top: 9, color: tokens.colorNeutralForeground3 }} />
      <input ref={ref} className={s.input} type="search" name="portal-search" role="combobox" aria-expanded={open} autoComplete="off" autoCorrect="off" spellCheck={false}
        data-1p-ignore data-lpignore="true" data-form-type="other"
        value={q} placeholder="Search resources, services, and docs (G+/)" aria-label="Search"
        onFocus={() => setOpen(true)} onChange={e => { setQ(e.target.value); setOpen(true) }}
        onKeyDown={e => { if (e.key === 'Enter') submit(q); if (e.key === 'Escape') { setOpen(false); ref.current?.blur() } }} />
      {q && <Button appearance="subtle" size="small" icon={<X size={14} />} aria-label="Clear search" style={{ position: 'absolute', right: 2, top: 2 }} onClick={() => { setQ(''); ref.current?.focus() }} />}
      {open && (
        <div className={s.pop}>
          {!term ? (
            <>
              {hist.length > 0 && <>
                <div className={s.head}><Text weight="semibold" size={400}>Search history</Text><Button size="small" onClick={clearHistory}>Clear all</Button></div>
                {hist.map(h => <div key={h} className={s.row} onClick={() => submit(h)}><History size={16} color={tokens.colorBrandForeground1} />{h}</div>)}
              </>}
              <div className={s.head} style={{ marginTop: 12 }}><Text weight="semibold" size={400}>Recent services</Text></div>
              {services.length === 0 ? <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Services you open will show up here.</Text> : (
                <div className={s.tiles}>{services.map(sv => (
                  <div key={sv.to + JSON.stringify(sv.params) + JSON.stringify(sv.search)} className={s.tile} onClick={() => goService(sv)}><ServiceIcon type={sv.icon} size={36} />{sv.title}</div>
                ))}</div>
              )}
              <div className={s.head} style={{ marginTop: 12 }}>
                <Text weight="semibold" size={400}>Recent resources</Text>
                <Button size="small" onClick={() => { setOpen(false); nav({ to: '/resources', search: { q: '' } }) }}>See more</Button>
              </div>
              {recent.length === 0 && <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Resources you open will show up here.</Text>}
              {recent.map(r => (
                <div key={r.id} className={s.row} onClick={() => goResource(r.id, r.name, r.type)}>
                  <ServiceIcon type={r.type} size={22} /><span style={{ flex: 1 }}>{r.name}</span><Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>{friendlyType(r.type)}</Text>
                </div>
              ))}
            </>
          ) : (
            <>
              <div className={s.head}><Text weight="semibold" size={400}>Services</Text></div>
              {svMatch.length === 0 && <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>No services match.</Text>}
              {svMatch.slice(0, 6).map(sv => <div key={sv.to + JSON.stringify(sv.params) + JSON.stringify(sv.search)} className={s.row} onClick={() => goService(sv)}><ServiceIcon type={sv.icon} size={22} />{sv.title}</div>)}
              <div className={s.head} style={{ marginTop: 8 }}><Text weight="semibold" size={400}>Resources</Text></div>
              {res.length === 0 && <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>No results were found.</Text>}
              {res.map(r => (
                <div key={r.id} className={s.row} onClick={() => goResource(r.id, r.name, r.type)}>
                  <ServiceIcon type={r.type} size={22} /><span style={{ flex: 1 }}>{r.name}</span><Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>{friendlyType(r.type)}</Text>
                </div>
              ))}
              {grps.length > 0 && <div className={s.head} style={{ marginTop: 8 }}><Text weight="semibold" size={400}>Resource groups</Text></div>}
              {grps.map(g => <div key={g.id} className={s.row} onClick={() => { setOpen(false); setQ(''); nav({ to: '/group/$rg', params: { rg: g.name } }) }}><ServiceIcon type="resourcegroup" size={22} />{g.name}</div>)}
              <div className={s.row} onClick={() => submit(q)}><Search size={16} />Search all resources for “{q}”</div>
            </>
          )}
          <div style={{ borderTop: `1px solid ${tokens.colorNeutralStroke2}`, marginTop: 10, paddingTop: 8 }}>
            <Text size={200}>Searching all subscriptions (the local subscription).</Text>
          </div>
        </div>
      )}
    </div>
  )
}
