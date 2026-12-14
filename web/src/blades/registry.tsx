import { lazy, type ComponentType, type LazyExoticComponent } from 'react'
import type { Resource } from '../api'

export interface BladeDef {
  key: string
  title: string
  component: LazyExoticComponent<ComponentType<{ resource: Resource }>>
}

/** Provider specific blades by resource type (lower case). Add one entry per service explorer. */
export const providerBlades: Record<string, BladeDef[]> = {
  'microsoft.storage/storageaccounts': [
    { key: 'explorer', title: 'Storage browser', component: lazy(() => import('./StorageExplorer')) },
  ],
}
