import { lazy, type ComponentType, type LazyExoticComponent } from 'react'
import type { Resource } from '../api'

export interface BladeDef {
  key: string
  title: string
  component: LazyExoticComponent<ComponentType<{ resource: Resource }>>
  /** show the blade only for matching resources (e.g. web apps vs function apps) */
  when?: (r: Resource) => boolean
}

const isWeb = (r: Resource) => r.properties.kind === 'webapp'

/** Provider specific blades by resource type (lower case). Add one entry per service explorer. */
export const providerBlades: Record<string, BladeDef[]> = {
  'microsoft.documentdb/databaseaccounts': [
    { key: 'msexplorer', title: 'Data Explorer', component: lazy(() => import('./CosmosEmulatorExplorer')) },
  ],
  'microsoft.cache/redis': [
    { key: 'explorer', title: 'Console & data', component: lazy(() => import('./RedisExplorer')) },
  ],
  'microsoft.sql/servers': [
    { key: 'query', title: 'Query editor', component: lazy(() => import('./SqlEditor')) },
  ],
  'microsoft.keyvault/vaults': [
    { key: 'explorer', title: 'Secrets, keys & certificates', component: lazy(() => import('./KeyVaultExplorer')) },
  ],
  'microsoft.storage/storageaccounts': [
    { key: 'explorer', title: 'Storage browser', component: lazy(() => import('./StorageExplorer')) },
    { key: 'sas', title: 'Shared access signature', component: lazy(() => import('./StorageSas')) },
  ],
  'microsoft.containerregistry/registries': [
    { key: 'iam', title: 'Access control (IAM)', component: lazy(() => import('./RegistryIam')) },
    { key: 'quickstart', title: 'Quick start', component: lazy(() => import('./RegistryQuickStart')) },
    { key: 'repos', title: 'Repositories', component: lazy(() => import('./RegistryRepos')) },
  ],
  'microsoft.web/sites': [
    { key: 'deployment', title: 'Deployment Center', component: lazy(() => import('./WebAppDeploy')), when: isWeb },
    { key: 'auth', title: 'Authentication', component: lazy(() => import('./WebAppAuth')), when: isWeb },
    { key: 'envvars', title: 'Environment variables', component: lazy(() => import('./WebAppEnv')), when: isWeb },
    { key: 'logstream', title: 'Log stream', component: lazy(() => import('./WebAppLogStream')), when: isWeb },
    { key: 'functions', title: 'Functions', component: lazy(() => import('./FunctionsList')), when: (r) => !isWeb(r) },
    { key: 'code', title: 'Code & deploy', component: lazy(() => import('./FunctionsCode')), when: (r) => !isWeb(r) },
    { key: 'config', title: 'Configuration', component: lazy(() => import('./FunctionsConfig')), when: (r) => !isWeb(r) },
  ],
}
