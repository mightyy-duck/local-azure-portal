import { useQuery } from '@tanstack/react-query'
import { apis, type CatalogItem } from './api'

/**
 * The backend has one Microsoft.Web/sites provider (App Service web apps and Function Apps share it, told apart by `kind`).
 * In the UI they are two services, like in Azure, so each gets its own menu entry, tile, create page and list.
 */
export interface Service extends CatalogItem {
  key: string
  /** value sent as properties.kind (only for the split Microsoft.Web/sites services) */
  kind?: string
  /** pass to <ServiceIcon type=...> */
  icon: string
}
const WEB = 'microsoft.web/sites'

export function splitCatalog(catalog: CatalogItem[]): Service[] {
  return catalog.flatMap((i): Service[] => {
    if (i.resource_type.toLowerCase() !== WEB) return [{ ...i, key: i.resource_type, icon: i.resource_type }]
    const p = i.schema.properties ?? {}
    return [
      {
        ...i, key: `${WEB}#webapp`, kind: 'webapp', icon: `${WEB}#webapp`, title: 'App Service',
        description: 'Run a web app from a container image in your Container registry.',
        schema: { properties: { image: { ...p.image, title: 'Container image' }, port: { ...p.port, title: 'App port' } } },
      },
      {
        ...i, key: `${WEB}#functionapp`, kind: 'functionapp', icon: `${WEB}#functionapp`, title: 'Function App',
        description: 'Event-driven functions on the official Azure Functions host.',
        schema: { properties: { runtime: p.runtime, runtimeVersion: p.runtimeVersion } },
      },
    ]
  })
}

export function useServices() {
  const q = useQuery({ queryKey: ['catalog'], queryFn: apis.catalog, staleTime: Infinity })
  return { ...q, data: q.data ? splitCatalog(q.data) : undefined }
}

/** Resources created before `kind` existed are function apps. */
export const kindOf = (r: { properties?: Record<string, unknown> }) => (r.properties?.kind as string | undefined) ?? 'functionapp'
export const findService = (list: Service[] | undefined, type: string, kind?: string) =>
  list?.find(s => s.resource_type.toLowerCase() === type.toLowerCase() && (!s.kind || !kind || s.kind === kind))
export const serviceLink = (s: Service) => ({
  to: '/service/$ns/$rtype' as const,
  params: { ns: s.resource_type.split('/')[0], rtype: s.resource_type.split('/')[1] },
  search: { kind: s.kind ?? '' },
})
