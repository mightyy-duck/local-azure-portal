import { MessageBar, MessageBarBody, Text } from '@fluentui/react-components'
import type { Resource } from '../api'

export default function RegistryIam({ resource: r }: { resource: Resource }) {
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12, maxWidth: 820 }}>
      <Text size={700} weight="semibold">{r.name} | Access control (IAM)</Text>
      <MessageBar><MessageBarBody>
        Access control is not enforced locally: everyone who can reach the registry port has full push and pull access (like the other local services).
        Role assignments and user management will arrive with the identity work (see App registrations for the simulated Entra ID).
      </MessageBarBody></MessageBar>
    </div>
  )
}
