import { Button, MessageBar, MessageBarBody, Text } from '@fluentui/react-components'
import { Open20Regular } from '@fluentui/react-icons'
import type { Resource } from '../api'

/**
 * The emulator's own Data Explorer, embedded. It breaks when its parent window is cross-origin, so the
 * portal serves it from its own origin through /cosmos-explorer/{rg}/{name}/ (a reverse proxy).
 */
export default function CosmosEmulatorExplorer({ resource: r }: { resource: Resource }) {
  const parts = r.id.split('/')
  const rg = parts[4]
  const name = parts[8]
  const src = `/cosmos-explorer/${rg}/${name}/explorer.html`
  const running = r.properties.powerState === 'Running'
  return (
    <div style={{ display: 'grid', gap: 8 }}>
      <div style={{ display: 'flex', gap: 12, alignItems: 'center' }}>
        <Text weight="semibold" size={400}>Data Explorer</Text>
        <Button size="small" icon={<Open20Regular />} as="a" href={src} target="_blank" rel="noreferrer">Open in new tab</Button>
      </div>
      {!running && <MessageBar intent="warning"><MessageBarBody>The resource is not running. Start it to use the explorer.</MessageBarBody></MessageBar>}
      <iframe title="Cosmos DB Data Explorer" src={src}
        style={{ width: '100%', height: 'calc(100vh - 240px)', minHeight: 480, border: '1px solid #8883', borderRadius: 4, background: '#fff' }} />
    </div>
  )
}
