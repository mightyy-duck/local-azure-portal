export const SUB = '00000000-0000-0000-0000-000000000001'

export interface Resource {
  id: string
  name: string
  type: string
  location: string
  tags: Record<string, string>
  properties: Record<string, any> & { provisioningState?: string; powerState?: string }
}
export interface Group { id: string; name: string; location: string; tags: Record<string, string> }
export interface CatalogItem {
  resource_type: string
  title: string
  description: string
  category: string
  est_ram_mb: number
  schema: { properties?: Record<string, SchemaProp>; required?: string[] }
  eula?: string | null
}
export interface SchemaProp {
  type: 'string' | 'integer' | 'boolean'
  title?: string
  description?: string
  enum?: string[]
  /** options depend on another field's value, e.g. version by runtime */
  enumBy?: { field: string; values: Record<string, string[]>; defaults?: Record<string, string> }
  default?: unknown
  secret?: boolean
}
export interface Connection {
  endpoints: Record<string, string>
  keys: Record<string, string>
  connection_strings: Record<string, string>
}
export interface Operation {
  id: string; resource_id: string; kind: string; status: string; message: string; started: string; finished?: string
}

export class ApiError extends Error {
  constructor(public status: number, public code: string, message: string) { super(message) }
}

export async function api<T = any>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    ...init,
    headers: { 'Content-Type': 'application/json', ...(init?.headers ?? {}) },
  })
  const text = await res.text()
  const body = text && (res.headers.get('content-type') ?? '').includes('json') ? JSON.parse(text) : text
  if (!res.ok) {
    const e = (body as any)?.error
    throw new ApiError(res.status, e?.code ?? 'Error', e?.message ?? ((typeof body === 'string' && body) || res.statusText))
  }
  return body as T
}

const base = `/subscriptions/${SUB}`

export const rgPath = (rg: string) => `${base}/resourcegroups/${rg}`
export const resPath = (r: { id: string }) => r.id
export function parseId(id: string) {
  const p = id.split('/').filter(Boolean)
  return { rg: p[3], ns: p[5], rtype: p[6], name: p[7], type: `${p[5]}/${p[6]}` }
}

/** Storage returns ARM's keys array; the UI wants a name->value map. */
function normConn(c: any): Connection {
  if (Array.isArray(c.keys)) c = { ...c, keys: Object.fromEntries(c.keys.map((k: any) => [k.keyName, k.value])) }
  return c as Connection
}

export const apis = {
  health: () => api<{ docker: boolean; dockerArch: string; dockerMemoryMb: number; version: string }>('/api/health'),
  catalog: () => api<{ value: CatalogItem[] }>('/api/catalog').then(r => r.value),
  groups: () => api<{ value: Group[] }>(`${base}/resourcegroups`).then(r => r.value),
  putGroup: (name: string, location = 'local', tags: Record<string, string> = {}) =>
    api<Group>(`${rgPath(name)}`, { method: 'PUT', body: JSON.stringify({ location, tags }) }),
  deleteGroup: (name: string) => api(`${rgPath(name)}`, { method: 'DELETE' }),
  resources: () => api<{ value: Resource[] }>(`${base}/resources`).then(r => r.value),
  resource: (id: string) => api<Resource>(id),
  putResource: async (rg: string, type: string, name: string, body: unknown) => {
    const res = await fetch(`${rgPath(rg)}/providers/${type}/${name}`, {
      method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body),
    })
    const json = await res.json()
    if (!res.ok) throw new ApiError(res.status, json.error?.code, json.error?.message)
    return json as Resource
  },
  deleteResource: (id: string) => api(id, { method: 'DELETE' }),
  action: (id: string, action: 'start' | 'stop' | 'restart') => api<Resource>(`${id}/${action}`, { method: 'POST' }),
  regenerateKey: (id: string, keyName: string) => api<any>(`${id}/regenerateKey?keyName=${encodeURIComponent(keyName)}`, { method: 'POST' }).then(normConn),
  connection: (id: string) => api<any>(`${id}/listKeys`, { method: 'POST' }).then(normConn),
  logs: (id: string) => api<string>(`${id}/logs?tail=300`),
  operations: () => api<{ value: Operation[] }>('/api/operations').then(r => r.value),
}

/** Data-plane call against a resource: `${resource.id}/data/${path}`. */
export async function dataCall<T = any>(r: { id: string }, path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${r.id}/data/${path}`, init)
  const ct = res.headers.get('content-type') ?? ''
  const text = await res.text()
  const body = text && ct.includes('json') ? JSON.parse(text) : text
  if (!res.ok) throw new ApiError(res.status, (body as any)?.error?.code ?? 'Error', (body as any)?.error?.message ?? res.statusText)
  return body as T
}
export const dataUrl = (r: { id: string }, path: string) => `${r.id}/data/${path}`
