import { ReactNode } from 'react'
import { Badge, Spinner, Text, tokens } from '@fluentui/react-components'
import type { Resource } from './api'

export function PageHeader({ title, subtitle, actions }: { title: string; subtitle?: string; actions?: ReactNode }) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '16px 24px 8px' }}>
      <div>
        <Text as="h1" size={600} weight="semibold" style={{ margin: 0, display: 'block' }}>{title}</Text>
        {subtitle && <Text style={{ color: tokens.colorNeutralForeground3 }}>{subtitle}</Text>}
      </div>
      <div style={{ display: 'flex', gap: 8 }}>{actions}</div>
    </div>
  )
}

export function Card({ children, style }: { children: ReactNode; style?: React.CSSProperties }) {
  return (
    <div style={{ background: tokens.colorNeutralBackground1, border: `1px solid ${tokens.colorNeutralStroke2}`, borderRadius: 4, padding: 16, ...style }}>
      {children}
    </div>
  )
}

export function StatusBadge({ r }: { r: Resource }) {
  const p = r.properties.provisioningState
  if (p === 'Creating' || p === 'Deleting') return <Badge appearance="tint" color="warning" icon={<Spinner size="extra-tiny" />}>{p}</Badge>
  if (p === 'Failed') return <Badge appearance="filled" color="danger">Failed</Badge>
  const power = r.properties.powerState
  return <Badge appearance="tint" color={power === 'Running' ? 'success' : 'subtle'}>{power ?? p}</Badge>
}

export function resourceLink(id: string) {
  const p = id.split('/').filter(Boolean)
  return { to: '/resource/$rg/$ns/$rtype/$name' as const, params: { rg: p[3], ns: p[5], rtype: p[6], name: p[7] }, search: { blade: 'overview' } }
}

const TYPE_NAMES: Record<string, string> = {
  'microsoft.containerregistry/registries': 'Container registry', 'microsoft.web/sites': 'App Service', 'microsoft.documentdb/databaseaccounts': 'Azure Cosmos DB account',
}
export const friendlyType = (t: string) => TYPE_NAMES[t.toLowerCase()] ?? t.split('/').pop()!.replace(/^./, c => c.toUpperCase())

export function Loading() { return <div style={{ padding: 24 }}><Spinner label="Loading…" /></div> }
