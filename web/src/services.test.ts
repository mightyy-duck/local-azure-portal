import { describe, expect, it } from 'vitest'
import { findService, kindOf, serviceLink, splitCatalog } from './services'
import type { CatalogItem } from './api'

const item = (t: string, props: CatalogItem['schema']['properties'] = {}): CatalogItem =>
  ({ resource_type: t, title: t, description: '', category: 'Compute', est_ram_mb: 1, schema: { properties: props } })
const sites = item('Microsoft.Web/sites', {
  kind: { type: 'string' }, image: { type: 'string' }, port: { type: 'integer' }, runtime: { type: 'string' }, runtimeVersion: { type: 'string' },
})

describe('service split', () => {
  const list = splitCatalog([item('Microsoft.Cache/redis'), sites])
  it('turns Microsoft.Web/sites into App Service and Function App, other services untouched', () => {
    expect(list.map(s => s.title)).toEqual(['Microsoft.Cache/redis', 'App Service', 'Function App'])
    expect(list.map(s => s.kind)).toEqual([undefined, 'webapp', 'functionapp'])
  })
  it('each service only offers its own settings and never a kind picker', () => {
    const [, web, fn] = list
    expect(Object.keys(web.schema.properties!)).toEqual(['image', 'port'])
    expect(Object.keys(fn.schema.properties!)).toEqual(['runtime', 'runtimeVersion'])
  })
  it('finds the right service by type and kind, and links carry the kind', () => {
    expect(findService(list, 'microsoft.web/sites', 'webapp')?.title).toBe('App Service')
    expect(findService(list, 'Microsoft.Web/sites', 'functionapp')?.title).toBe('Function App')
    expect(findService(list, 'Microsoft.Cache/redis')?.key).toBe('Microsoft.Cache/redis')
    expect(serviceLink(list[1]).search).toEqual({ kind: 'webapp' })
  })
  it('resources without a kind are function apps', () => {
    expect(kindOf({ properties: {} })).toBe('functionapp')
    expect(kindOf({ properties: { kind: 'webapp' } })).toBe('webapp')
  })
})
