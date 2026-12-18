/** Official Azure service icons (downloaded from az-icons.com into public/icons/azure). */
const FILES: Record<string, string> = {
  'microsoft.cache/redis': 'cache-redis',
  'microsoft.storage/storageaccounts': 'storage-accounts',
  'microsoft.keyvault/vaults': 'key-vaults',
  'microsoft.sql/servers': 'sql-server',
  'microsoft.documentdb/databaseaccounts': 'azure-cosmos-db',
  'microsoft.web/sites': 'function-apps',
  'microsoft.servicebus/namespaces': 'azure-service-bus',
  'microsoft.eventhub/namespaces': 'event-hubs',
  'microsoft.datafactory/factories': 'data-factories',
  'microsoft.appconfiguration/configurationstores': 'app-configuration',
  'microsoft.dbforpostgresql/flexibleservers': 'azure-database-postgresql-server',
  'microsoft.dbformysql/flexibleservers': 'azure-database-mysql-server',
  'microsoft.containerregistry/registries': 'container-registries',
  'app-registrations': 'app-registrations',
  'resourcegroup': 'resource-groups',
  'subscription': 'subscriptions',
}

export function ServiceIcon({ type, size = 20, style }: { type: string; size?: number; style?: React.CSSProperties }) {
  const file = FILES[type.toLowerCase()]
  if (!file) return <span style={{ width: size, height: size, display: 'inline-block', ...style }} />
  return <img src={`/icons/azure/${file}.svg`} width={size} height={size} alt="" aria-hidden="true" style={{ flexShrink: 0, verticalAlign: 'middle', ...style }} />
}
