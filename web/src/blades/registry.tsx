import { lazy, type ComponentType, type LazyExoticComponent } from 'react'
import type { Resource } from '../api'

export interface BladeDef {
  key: string
  title: string
  component: LazyExoticComponent<ComponentType<{ resource: Resource }>>
}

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
    { key: 'repos', title: 'Repositories', component: lazy(() => import('./RegistryRepos')) },
  ],
  'microsoft.web/sites': [
    { key: 'functions', title: 'Functions', component: lazy(() => import('./FunctionsList')) },
    { key: 'code', title: 'Code & deploy', component: lazy(() => import('./FunctionsCode')) },
    { key: 'config', title: 'Configuration', component: lazy(() => import('./FunctionsConfig')) },
  ],
}
