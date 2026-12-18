/** Helpers and menu definition for App Service web apps (modelled on the real portal's Web App blade). */
export interface WebMenuItem { key: string; title: string; group?: string }

export const WEB_MENU: WebMenuItem[] = [
  { key: 'overview', title: 'Overview' }, { key: 'activity', title: 'Activity log' }, { key: 'iam', title: 'Access control (IAM)' },
  { key: 'slots', title: 'Deployment slots', group: 'Deployment' }, { key: 'deployment', title: 'Deployment Center', group: 'Deployment' },
  { key: 'envvars', title: 'Environment variables', group: 'Settings' }, { key: 'config', title: 'Configuration', group: 'Settings' },
  { key: 'instances', title: 'Instances', group: 'Settings' }, { key: 'auth', title: 'Authentication', group: 'Settings' },
  { key: 'identity', title: 'Identity', group: 'Settings' }, { key: 'backups', title: 'Backups', group: 'Settings' },
  { key: 'domains', title: 'Custom domains', group: 'Settings' }, { key: 'certificates', title: 'Certificates', group: 'Settings' },
  { key: 'networking', title: 'Networking', group: 'Settings' }, { key: 'webjobs', title: 'WebJobs', group: 'Settings' },
  { key: 'connector', title: 'Service Connector', group: 'Settings' }, { key: 'locks', title: 'Locks', group: 'Settings' },
  { key: 'perf', title: 'Load testing', group: 'Performance' },
  { key: 'plan', title: 'Scale up', group: 'App Service plan' }, { key: 'scaleout', title: 'Scale out', group: 'App Service plan' },
  { key: 'devtools', title: 'Console', group: 'Development Tools' }, { key: 'ssh', title: 'SSH', group: 'Development Tools' },
  { key: 'apim', title: 'API Management', group: 'API' }, { key: 'cors', title: 'CORS', group: 'API' },
  { key: 'alerts', title: 'Alerts', group: 'Monitoring' }, { key: 'metrics', title: 'Metrics', group: 'Monitoring' },
  { key: 'logs', title: 'Logs', group: 'Monitoring' }, { key: 'health', title: 'Health check', group: 'Monitoring' },
  { key: 'appinsights', title: 'Application Insights', group: 'Monitoring' }, { key: 'diag', title: 'Diagnostic settings', group: 'Monitoring' },
  { key: 'applogs', title: 'App Service logs', group: 'Monitoring' }, { key: 'logstream', title: 'Log stream', group: 'Monitoring' },
  { key: 'tasks', title: 'Tasks', group: 'Automation' }, { key: 'export', title: 'Export template', group: 'Automation' },
  { key: 'health2', title: 'Resource health', group: 'Support + troubleshooting' }, { key: 'support', title: 'New support request', group: 'Support + troubleshooting' },
]
/** groups that start collapsed, as in the real portal */
export const WEB_COLLAPSED = ['Performance', 'App Service plan', 'Development Tools', 'API', 'Automation', 'Support + troubleshooting']

export interface ParsedImage { source: 'acr' | 'other'; registry: string; image: string; tag: string }
/** Splits "localhost:5000/team/app:v1" into registry / image / tag (tag defaults to latest). */
export function parseImage(full: string, loginServers: string[]): ParsedImage {
  const slash = full.lastIndexOf('/')
  const colon = full.lastIndexOf(':')
  const hasTag = colon > slash
  const ref = hasTag ? full.slice(0, colon) : full
  const tag = hasTag ? full.slice(colon + 1) : 'latest'
  const reg = loginServers.find(l => ref.startsWith(`${l}/`))
  return reg ? { source: 'acr', registry: reg, image: ref.slice(reg.length + 1), tag } : { source: 'other', registry: '', image: ref, tag }
}
export function joinImage(p: ParsedImage): string {
  const ref = p.source === 'acr' && p.registry ? `${p.registry}/${p.image}` : p.image
  return `${ref}:${p.tag || 'latest'}`
}
