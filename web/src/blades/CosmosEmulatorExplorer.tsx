import { Button, MessageBar, MessageBarBody, Text } from '@fluentui/react-components'
import { Open20Regular } from '@fluentui/react-icons'
import type { Resource } from '../api'

/** Microsoft's own Data Explorer, shipped inside the emulator container and published on its explorer port. */
export default function CosmosEmulatorExplorer({ resource: r }: { resource: Resource }) {
  const port = r.properties.ports?.explorer
  const url = `${r.properties.protocol === 'https' ? 'https' : 'http'}://${window.location.hostname}:${port}/`
  const running = r.properties.powerState === 'Running'
  if (!port) return <MessageBar intent="warning"><MessageBarBody>The emulator explorer port is not available.</MessageBarBody></MessageBar>
  return (
    <div style={{ display: 'grid', gap: 8 }}>
      <div style={{ display: 'flex', gap: 12, alignItems: 'center' }}>
        <Text weight="semibold" size={400}>Data Explorer (Microsoft emulator)</Text>
        <Button size="small" icon={<Open20Regular />} as="a" href={url} target="_blank" rel="noreferrer">Open in new tab</Button>
        <Text size={200}>{url}</Text>
      </div>
      {!running && <MessageBar intent="warning"><MessageBarBody>The resource is not running. Start it to use the explorer.</MessageBarBody></MessageBar>}
      {r.properties.protocol === 'https' && <MessageBar intent="info"><MessageBarBody>HTTPS mode uses a self-signed certificate. If the frame stays blank, open the link in a new tab and accept the certificate once.</MessageBarBody></MessageBar>}
      <iframe title="Cosmos DB emulator Data Explorer" src={url}
        style={{ width: '100%', height: 'calc(100vh - 260px)', minHeight: 480, border: '1px solid #8883', borderRadius: 4, background: '#fff' }} />
    </div>
  )
}
