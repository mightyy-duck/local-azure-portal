/** Official Azure service icons (downloaded from az-icons.com into public/icons/azure). */
const FILES: Record<string, string> = {
  'microsoft.cache/redis': 'cache-redis',
  'microsoft.storage/storageaccounts': 'storage-accounts',
  'microsoft.keyvault/vaults': 'key-vaults',
  'microsoft.sql/servers': 'sql-server',
  'microsoft.documentdb/databaseaccounts': 'azure-cosmos-db',
  'microsoft.web/sites': 'app-services',
  'microsoft.web/sites#functionapp': 'function-apps',
  'microsoft.web/sites#webapp': 'app-services',
  'microsoft.servicebus/namespaces': 'azure-service-bus',
  'microsoft.eventhub/namespaces': 'event-hubs',
  'microsoft.datafactory/factories': 'data-factories',
  'microsoft.appconfiguration/configurationstores': 'app-configuration',
  'microsoft.dbforpostgresql/flexibleservers': 'azure-database-postgresql-server',
  'microsoft.dbformysql/flexibleservers': 'azure-database-mysql-server',
  'microsoft.containerregistry/registries': 'container-registries',
  'microsoft.web/hostingenvironments': 'app-service-environments',
  'microsoft.certificateregistration/certificateorders': 'app-service-certificates',
  'app-registrations': 'app-registrations',
  'resourcegroup': 'resource-groups',
  'subscription': 'subscriptions',
}

/** `kind` (resource properties.kind) lets one ARM type show App Service or Function App artwork. */
export function ServiceIcon({ type, size = 20, style, kind }: { type: string; size?: number; style?: React.CSSProperties; kind?: string }) {
  const t = type.toLowerCase()
  const file = (kind && FILES[`${t}#${kind.toLowerCase()}`]) || FILES[t]
  if (!file) return <span style={{ width: size, height: size, display: 'inline-block', ...style }} />
  return <img src={`/icons/azure/${file}.svg`} width={size} height={size} alt="" aria-hidden="true" style={{ flexShrink: 0, verticalAlign: 'middle', ...style }} />
}
