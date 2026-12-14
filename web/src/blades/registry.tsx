import { type ComponentType, type LazyExoticComponent } from 'react'
import type { Resource } from '../api'

export interface BladeDef {
  key: string
  title: string
  component: LazyExoticComponent<ComponentType<{ resource: Resource }>>
}

/** Provider specific blades by resource type (lower case). Added by each service. */
export const providerBlades: Record<string, BladeDef[]> = {}
