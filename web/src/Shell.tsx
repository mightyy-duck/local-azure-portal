import { useState } from 'react'
import { Link, Outlet, useNavigate, useRouterState } from '@tanstack/react-router'
import { useQuery } from '@tanstack/react-query'
import {
  Badge, Button, Input, makeStyles, mergeClasses, MessageBar, MessageBarBody, Popover, PopoverSurface, PopoverTrigger,
  Text, tokens, Tooltip,
} from '@fluentui/react-components'
import {
  Alert24Regular, Add24Regular, AppsListDetail24Regular, Home24Regular, Navigation24Regular, Search20Regular,
  WeatherMoon24Regular, WeatherSunny24Regular, History24Regular, Dismiss16Regular, ArrowSync24Regular,
} from '@fluentui/react-icons'
import { apis } from './api'
import { clearNotices, markAllRead, useNotices } from './events'
import { toggleTheme, useTheme } from './theme'
import { ServiceIcon } from './icons'

const useStyles = makeStyles({
  root: { display: 'flex', flexDirection: 'column', height: '100vh', backgroundColor: tokens.colorNeutralBackground2 },
  top: {
    display: 'flex', alignItems: 'center', gap: '12px', height: '48px', padding: '0 12px', flexShrink: 0,
    backgroundColor: '#1b1a19', color: '#fff',
  },
  brand: { fontWeight: 600, fontSize: '16px', color: '#fff', textDecoration: 'none', whiteSpace: 'nowrap' },
  search: { flex: 1, maxWidth: '640px', marginLeft: '12px' },
  topBtn: { color: '#fff', minWidth: 'auto' },
  body: { display: 'flex', flex: 1, minHeight: 0 },
  nav: {
    width: '240px', flexShrink: 0, padding: '8px 0', overflowY: 'auto',
    backgroundColor: tokens.colorNeutralBackground1, borderRight: `1px solid ${tokens.colorNeutralStroke2}`,
  },
  navCollapsed: { width: '0px', padding: 0, overflow: 'hidden', borderRight: 'none' },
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
  { to: '/', label: 'Home', icon: <Home24Regular /> },
  { to: '/create', label: 'Create a resource', icon: <Add24Regular /> },
  { to: '/resources', label: 'All resources', icon: <AppsListDetail24Regular /> },
  { to: '/groups', label: 'Resource groups', icon: <ServiceIcon type="resourcegroup" size={24} /> },
  { to: '/activity', label: 'Activity log', icon: <History24Regular /> },
  { to: '/environment', label: 'Environment', icon: <ArrowSync24Regular /> },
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
            icon={<span style={{ position: 'relative', display: 'inline-flex' }}><Alert24Regular />
              {unread > 0 && <Badge size="extra-small" color="danger" style={{ position: 'absolute', top: -2, right: -2 }} />}</span>} />
        </Tooltip>
      </PopoverTrigger>
      <PopoverSurface style={{ width: 360, maxHeight: 420, overflow: 'auto', padding: 0 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', padding: '8px 12px', alignItems: 'center' }}>
          <Text weight="semibold">Notifications</Text>
          <Button size="small" appearance="subtle" icon={<Dismiss16Regular />} onClick={clearNotices}>Clear</Button>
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
  const [open, setOpen] = useState(true)
  const [q, setQ] = useState('')
  const nav = useNavigate()
  const path = useRouterState({ select: r => r.location.pathname })
  const { mode } = useTheme()
  const health = useQuery({ queryKey: ['health'], queryFn: apis.health, refetchInterval: 15_000 })
  const catalog = useQuery({ queryKey: ['catalog'], queryFn: apis.catalog, staleTime: Infinity })

  return (
    <div className={s.root}>
      <header className={s.top}>
        <Button appearance="transparent" className={s.topBtn} aria-label="Toggle navigation" icon={<Navigation24Regular />} onClick={() => setOpen(o => !o)} />
        <Link to="/" className={s.brand}>Local Azure Portal</Link>
        <form className={s.search} onSubmit={e => { e.preventDefault(); nav({ to: '/resources', search: { q } }) }}>
          <Input value={q} onChange={(_, d) => setQ(d.value)} placeholder="Search resources" contentBefore={<Search20Regular />} style={{ width: '100%' }} />
        </form>
        <div style={{ flex: 1 }} />
        <Notifications />
        <Tooltip content={mode === 'dark' ? 'Light theme' : 'Dark theme'} relationship="label">
          <Button appearance="transparent" className={s.topBtn} aria-label="Toggle theme" onClick={toggleTheme}
            icon={mode === 'dark' ? <WeatherSunny24Regular /> : <WeatherMoon24Regular />} />
        </Tooltip>
      </header>
      <div className={s.body}>
        <nav className={mergeClasses(s.nav, !open && s.navCollapsed)} aria-label="Primary">
          {NAV.map(n => (
            <Link key={n.to} to={n.to} className={mergeClasses(s.navItem, (n.to === '/' ? path === '/' : path.startsWith(n.to)) && s.navActive)}>
              {n.icon}<span>{n.label}</span>
            </Link>
          ))}
          <Text size={200} style={{ padding: '16px 16px 4px', display: 'block', color: tokens.colorNeutralForeground3 }}>Services</Text>
          {catalog.data?.map(c => (
            <Link key={c.resource_type} to="/service/$ns/$rtype" params={{ ns: c.resource_type.split('/')[0], rtype: c.resource_type.split('/')[1] }} className={mergeClasses(s.navItem, path.toLowerCase().startsWith(`/service/${c.resource_type.toLowerCase()}`) && s.navActive)}>
              <ServiceIcon type={c.resource_type} size={24} /><span>{c.title}</span>
            </Link>
          ))}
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
