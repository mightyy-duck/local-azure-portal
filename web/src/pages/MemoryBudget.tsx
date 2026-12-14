import { useQuery } from '@tanstack/react-query'
import { Text, tokens } from '@fluentui/react-components'
import { apis } from '../api'
import { Card } from '../ui'

/** Estimated RAM of running resources vs the memory Docker has. Idle resources stop automatically (see PORTAL_IDLE_STOP_MINUTES). */
export function useMemoryBudget() {
  const health = useQuery({ queryKey: ['health'], queryFn: apis.health, staleTime: 60_000 })
  const resources = useQuery({ queryKey: ['resources'], queryFn: apis.resources })
  const catalog = useQuery({ queryKey: ['catalog'], queryFn: apis.catalog })
  const est = (type: string) => catalog.data?.find(c => c.resource_type.toLowerCase() === type.toLowerCase())?.est_ram_mb ?? 0
  const running = (resources.data ?? []).filter(r => r.properties.powerState === 'Running')
  const usedMb = running.reduce((n, r) => n + est(r.type), 0)
  return { usedMb, runningCount: running.length, totalMb: health.data?.dockerMemoryMb ?? 0, est, ready: !!catalog.data && !!resources.data }
}

export function MemoryBudgetCard() {
  const b = useMemoryBudget()
  if (!b.ready) return null
  const pct = b.totalMb ? Math.round((b.usedMb / b.totalMb) * 100) : 0
  const color = pct > 80 ? tokens.colorPaletteRedForeground1 : pct > 50 ? tokens.colorPaletteMarigoldForeground1 : tokens.colorPaletteGreenForeground1
  return (
    <Card>
      <Text weight="semibold" size={400} block>Memory budget</Text>
      <Text size={600} weight="semibold" style={{ color }}>{(b.usedMb / 1024).toFixed(1)} GB</Text>
      <Text> estimated for {b.runningCount} running resource{b.runningCount === 1 ? '' : 's'}{b.totalMb ? ` of ${(b.totalMb / 1024).toFixed(1)} GB available to Docker (${pct}%)` : ''}</Text>
      <div style={{ height: 6, borderRadius: 3, background: tokens.colorNeutralBackground5, marginTop: 6 }}>
        <div style={{ width: `${Math.min(100, pct)}%`, height: '100%', borderRadius: 3, background: color }} />
      </div>
      <Text size={200} block style={{ color: tokens.colorNeutralForeground3, marginTop: 6 }}>Idle resources are stopped automatically and start again when used.</Text>
    </Card>
  )
}
