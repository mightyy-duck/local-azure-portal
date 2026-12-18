import { api } from '../api'

export interface Secret { keyId: string; description?: string; hint: string; created: number; expires: number }
export interface AppReg {
  appId: string; id: string; displayName: string
  redirectUris: string[]; spaRedirectUris?: string[]; publicClientRedirectUris?: string[]
  secrets: Secret[]; identifierUris: string[]; appRoles: { id: string; value: string; displayName?: string }[]; scopes: string[]
  assignedUsers: string[]; signInAudience?: string; state?: string; deletedDateTime?: number | null; createdDateTime?: number | string
}
export interface User { oid: string; upn: string; name: string; roles: string[]; groups: string[] }
export interface Info { tenantId: string; authority: string; issuer: string; openidConfiguration: string }

export const listApps = (deleted = false) => api<AppReg[]>(`/api/entra/apps${deleted ? '?deleted=true' : ''}`)
export const putApp = (id: string, body: Partial<Record<keyof AppReg, unknown>>) => api<AppReg>(`/api/entra/apps/${id}`, { method: 'PUT', body: JSON.stringify(body) })

export const nowSec = () => Math.floor(Date.now() / 1000)
export const fmtDate = (v?: number | string | null) => (v ? new Date(Number(v) * 1000).toLocaleDateString() : '—')
/** Certificates & secrets column of the real list: Expired / Current / none. */
export function secretStatus(a: AppReg): 'Expired' | 'Current' | '—' {
  if (!a.secrets?.length) return '—'
  return a.secrets.some(s => s.expires < nowSec()) ? 'Expired' : 'Current'
}
export const AUDIENCE: Record<string, string> = {
  AzureADMyOrg: 'My organization only',
  AzureADMultipleOrgs: 'Any organization (multitenant)',
}
const COLORS = ['#e81123', '#0078d4', '#107c10', '#8764b8', '#ca5010', '#00b7c3', '#498205', '#c239b3']
export const avatarColor = (s: string) => COLORS[[...s].reduce((a, c) => a + c.charCodeAt(0), 0) % COLORS.length]
export function endpoints(info: Info, tenant = info.tenantId) {
  const b = info.authority
  return [
    ['OAuth 2.0 authorization endpoint (v2)', `${b}/oauth2/v2.0/authorize`],
    ['OAuth 2.0 token endpoint (v2)', `${b}/oauth2/v2.0/token`],
    ['OAuth 2.0 logout endpoint (v2)', `${b}/oauth2/v2.0/logout`],
    ['OpenID Connect metadata document', info.openidConfiguration],
    ['JSON Web Key Set (JWKS)', `${b}/discovery/v2.0/keys`],
    ['UserInfo endpoint', `${b.replace(`/${tenant}`, '')}/oidc/userinfo`],
    ['Issuer', info.issuer],
  ] as [string, string][]
}
