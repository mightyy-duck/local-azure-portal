import { Button, MessageBar, MessageBarBody, Text, tokens } from '@fluentui/react-components'
import { Open20Regular } from '@fluentui/react-icons'
import type { Resource } from '../api'
import { Card } from '../ui'
import { ServiceIcon } from '../icons'

/**
 * Microsoft's own Data Explorer ships inside the emulator container (explorer.html on its explorer port).
 * It cannot be embedded: inside an iframe it switches to "hosted by the portal" mode and shows an empty tree,
 * so we open it as its own page.
 */
export default function CosmosEmulatorExplorer({ resource: r }: { resource: Resource }) {
  const port = r.properties.ports?.explorer
  const running = r.properties.powerState === 'Running'
  if (!port) return <MessageBar intent="warning"><MessageBarBody>The emulator explorer port is not available.</MessageBarBody></MessageBar>
  const url = `${r.properties.protocol === 'https' ? 'https' : 'http'}://${window.location.hostname}:${port}/explorer.html`
  return (
    <Card style={{ maxWidth: 560, display: 'grid', gap: 12, justifyItems: 'start' }}>
      <ServiceIcon type={r.type} size={48} />
      <Text weight="semibold" size={500}>Azure Cosmos DB Data Explorer</Text>
      <Text style={{ color: tokens.colorNeutralForeground3 }}>
        The emulator's own Data Explorer: browse databases and containers, run queries, and edit items.
      </Text>
      {!running && <MessageBar intent="warning"><MessageBarBody>The resource is not running. Start it first.</MessageBarBody></MessageBar>}
      {r.properties.protocol === 'https' && <MessageBar intent="info"><MessageBarBody>HTTPS mode uses a self-signed certificate; accept it once in the new tab.</MessageBarBody></MessageBar>}
      <Button appearance="primary" size="large" icon={<Open20Regular />} as="a" href={url} target="_blank" rel="noreferrer" disabled={!running}>Open Data Explorer</Button>
      <Text size={200}>{url}</Text>
    </Card>
  )
}
