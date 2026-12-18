import { Text, tokens } from '@fluentui/react-components'
import type { Resource } from '../api'
import { Card } from '../ui'

export default function RegistryQuickStart({ resource: r }: { resource: Resource }) {
  const login = (r.properties.loginServer as string) ?? 'localhost:5000'
  const code = { fontFamily: 'ui-monospace, Consolas, monospace', background: tokens.colorNeutralBackground2, padding: '6px 10px', display: 'block', overflowWrap: 'anywhere' as const }
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12, maxWidth: 820 }}>
      <Text size={700} weight="semibold">{r.name} | Quick start</Text>
      <Card><div style={{ display: 'grid', gap: 8 }}>
        <Text weight="semibold" size={400}>1. Tag your image</Text>
        <code style={code}>docker tag myapp:latest {login}/myapp:v1</code>
        <Text weight="semibold" size={400}>2. Push it</Text>
        <code style={code}>docker push {login}/myapp:v1</code>
        <Text weight="semibold" size={400}>3. Run it in App Service</Text>
        <Text>Create an App Service, choose type <b>webapp</b> and set the image to <b>{login}/myapp:v1</b> (or use Deployment center on an existing web app).</Text>
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>Login server <b>{login}</b>. No sign-in is needed locally (full access). Images are stored in a local volume and work offline.</Text>
      </div></Card>
    </div>
  )
}
