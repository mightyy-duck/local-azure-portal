import { useState } from 'react'
import { Link, Outlet, useRouterState } from '@tanstack/react-router'
import { useQuery } from '@tanstack/react-query'
import {
  Badge, Button, makeStyles, mergeClasses, MessageBar, MessageBarBody, Popover, PopoverSurface, PopoverTrigger,
  Text, tokens, Tooltip,
} from '@fluentui/react-components'
import { Bell, Gauge, History, House, List, Menu, Moon, Plus, RefreshCcw, Sun, X } from 'lucide-react'
import { apis } from './api'
import { clearNotices, markAllRead, useNotices } from './events'
import { toggleTheme, useTheme } from './theme'
import { ServiceIcon } from './icons'
import { GlobalSearch } from './GlobalSearch'
import { serviceLink, useServices } from './services'
import { addService } from './recents'

const useStyles = makeStyles({
  root: { display: 'flex', flexDirection: 'column', height: '100vh', backgroundColor: tokens.colorNeutralBackground2 },
  top: {
    display: 'flex', alignItems: 'center', gap: '12px', height: '48px', padding: '0 12px', flexShrink: 0,
    backgroundColor: '#1b1a19', color: '#fff',
  },
  brand: { display: 'flex', alignItems: 'center', gap: '8px', fontWeight: 600, fontSize: '16px', color: '#fff', textDecoration: 'none', whiteSpace: 'nowrap' },
  search: { flex: 1, maxWidth: '640px', marginLeft: '12px' },
  topBtn: { color: '#fff', minWidth: 'auto' },
  body: { display: 'flex', flex: 1, minHeight: 0 },
  nav: {
    width: '240px', flexShrink: 0, padding: '8px 0', overflowY: 'auto',
    backgroundColor: tokens.colorNeutralBackground1, borderRight: `1px solid ${tokens.colorNeutralStroke2}`,
  },
  navCollapsed: { width: '56px', overflowX: 'hidden' },
  navItemCollapsed: { padding: '8px 16px', gap: 0, '& > span:last-child': { display: 'none' } },
  navItem: {
    display: 'flex', alignItems: 'center', gap: '12px', padding: '8px 16px', textDecoration: 'none',
    color: tokens.colorNeutralForeground1, fontSize: '14px',
    ':hover': { backgroundColor: tokens.colorNeutralBackground1Hover },
  },
  navActive: { backgroundColor: tokens.colorNeutralBackground1Selected, fontWeight: 600 },
  main: { flex: 1, overflow: 'auto', minWidth: 0 },
  notice: { padding: '8px 12px', borderBottom: `1px solid ${tokens.colorNeutralStroke2}`, display: 'grid', gap: '2px' },
})

const NAV = [
  { to: '/', label: 'Home', icon: <House /> },
  { to: '/create', label: 'Create a resource', icon: <Plus /> },
  { to: '/resources', label: 'All resources', icon: <List /> },
  { to: '/groups', label: 'Resource groups', icon: <ServiceIcon type="resourcegroup" size={24} /> },
  { to: '/activity', label: 'Activity log', icon: <History /> },
  { to: '/app-registrations', label: 'App registrations', icon: <ServiceIcon type="app-registrations" size={24} /> },
  { to: '/traffic', label: 'Traffic shaper', icon: <Gauge /> },
  { to: '/environment', label: 'Environment', icon: <RefreshCcw /> },
]

function Notifications() {
  const s = useStyles()
  const notices = useNotices()
  const unread = notices.filter(n => !n.read).length
  return (
    <Popover positioning="below-end" onOpenChange={(_, d) => !d.open && markAllRead()}>
      <PopoverTrigger disableButtonEnhancement>
        <Tooltip content="Notifications" relationship="label">
          <Button appearance="transparent" className={s.topBtn} aria-label="Notifications"
            icon={<span style={{ position: 'relative', display: 'inline-flex' }}><Bell />
              {unread > 0 && <Badge size="extra-small" color="danger" style={{ position: 'absolute', top: -2, right: -2 }} />}</span>} />
        </Tooltip>
      </PopoverTrigger>
      <PopoverSurface style={{ width: 360, maxHeight: 420, overflow: 'auto', padding: 0 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', padding: '8px 12px', alignItems: 'center' }}>
          <Text weight="semibold">Notifications</Text>
          <Button size="small" appearance="subtle" icon={<X />} onClick={clearNotices}>Clear</Button>
        </div>
        {notices.length === 0 && <div className={s.notice}><Text>No notifications</Text></div>}
        {notices.map(n => (
          <div key={n.id} className={s.notice}>
            <Text weight="semibold" style={{ color: n.level === 'error' ? tokens.colorPaletteRedForeground1 : n.level === 'success' ? tokens.colorPaletteGreenForeground1 : undefined }}>{n.title}</Text>
            {n.message && <Text size={200}>{n.message}</Text>}
            <Text size={100} style={{ color: tokens.colorNeutralForeground3 }}>{new Date(n.time).toLocaleTimeString()}</Text>
          </div>
        ))}
      </PopoverSurface>
    </Popover>
  )
}

export function Shell() {
  const s = useStyles()
  const [open, setOpen] = useState(() => localStorage.getItem('nav-open') !== '0')
  const toggleNav = () => setOpen(o => { localStorage.setItem('nav-open', o ? '0' : '1'); return !o })
  const path = useRouterState({ select: r => r.location.pathname })
  const { mode } = useTheme()
  const health = useQuery({ queryKey: ['health'], queryFn: apis.health, refetchInterval: 15_000 })
  const catalog = useServices()
  const search = useRouterState({ select: r => r.location.search as { kind?: string } })

  return (
    <div className={s.root}>
      <header className={s.top}>
        <Button appearance="transparent" className={s.topBtn} aria-label="Toggle navigation" icon={<Menu />} onClick={toggleNav} />
        <Link to="/" className={s.brand}><img src="/logo.svg" alt="" width={26} height={26} />Local Azure Portal</Link>
        <GlobalSearch />
        <div style={{ flex: 1 }} />
        <Notifications />
        <Tooltip content={mode === 'dark' ? 'Light theme' : 'Dark theme'} relationship="label">
          <Button appearance="transparent" className={s.topBtn} aria-label="Toggle theme" onClick={toggleTheme}
            icon={mode === 'dark' ? <Sun /> : <Moon />} />
        </Tooltip>
      </header>
      <div className={s.body}>
        <nav className={mergeClasses(s.nav, !open && s.navCollapsed)} aria-label="Primary">
          {NAV.map(n => (
            <Link key={n.to} to={n.to} title={n.label} onClick={() => n.to === '/app-registrations' && addService({ to: '/app-registrations', title: 'App registrations', icon: 'app-registrations' })} className={mergeClasses(s.navItem, !open && s.navItemCollapsed, (n.to === '/' ? path === '/' : path.startsWith(n.to)) && s.navActive)}>
              {n.icon}<span>{n.label}</span>
            </Link>
          ))}
          <Text size={200} style={{ padding: '16px 16px 4px', display: open ? 'block' : 'none', color: tokens.colorNeutralForeground3 }}>Services</Text>
          {catalog.data?.map(c => {
            const l = serviceLink(c)
            const active = path.toLowerCase().startsWith(`/service/${c.resource_type.toLowerCase()}`) && (!c.kind || search.kind === c.kind)
            return (
              <Link key={c.key} {...l} onClick={() => addService({ to: l.to, params: l.params, search: l.search, title: c.title, icon: c.icon })} title={c.title} className={mergeClasses(s.navItem, !open && s.navItemCollapsed, active && s.navActive)}>
                <ServiceIcon type={c.icon} size={24} /><span>{c.title}</span>
              </Link>
            )
          })}
        </nav>
        <main className={s.main}>
          {health.data && !health.data.docker && (
            <MessageBar intent="error"><MessageBarBody>Docker is not reachable. Start Docker to create or manage resources.</MessageBarBody></MessageBar>
          )}
          <Outlet />
        </main>
      </div>
    </div>
  )
}
