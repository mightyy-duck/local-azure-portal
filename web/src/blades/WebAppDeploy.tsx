import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button, Input, Text, Field } from '@fluentui/react-components'
import { Rocket } from 'lucide-react'
import { api, type Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

export default function WebAppDeploy({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const [image, setImage] = useState<string>((r.properties.image as string) ?? '')
  const [port, setPort] = useState<string>(String(r.properties.appPort ?? 80))
  // images pushed to the portal's own registries, offered as a hint
  const regs = useQuery({
    queryKey: ['registries-all'],
    queryFn: async () => {
      const all = await api<{ value: { id: string; type: string; properties: { loginServer?: string } }[] }>(`/subscriptions/00000000-0000-0000-0000-000000000001/resources`)
      return all.value.filter(x => x.type.toLowerCase() === 'microsoft.containerregistry/registries')
    },
  })
  const save = useMutation({
    mutationFn: () => api(`${r.id}/configure`, { method: 'POST', body: JSON.stringify({ image: image.trim(), port: Number(port) }) }),
    onSuccess: () => { notify('success', 'Redeployed', 'The app now runs the selected image.'); qc.invalidateQueries({ queryKey: ['resource'] }) },
    onError: (e: Error) => notify('error', 'Redeploy failed', e.message),
  })
  const url = `http://localhost:${(r.properties.ports as { main?: number } | undefined)?.main ?? ''}`
  return (
    <Card style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 10, maxWidth: 760 }}>
      <Text weight="semibold" size={400}>Container image</Text>
      <Field label="Image (registry/repository:tag)"><Input value={image} onChange={(_, d) => setImage(d.value)} placeholder="localhost:5000/myapp:v1" /></Field>
      <Field label="App port (WEBSITES_PORT)"><Input value={port} onChange={(_, d) => setPort(d.value)} style={{ width: 120 }} /></Field>
      {(regs.data ?? []).length > 0 && (
        <Text size={200}>Your registries: {(regs.data ?? []).map(x => x.properties.loginServer).filter(Boolean).join(', ')}</Text>
      )}
      <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
        <Button appearance="primary" icon={<Rocket />} disabled={!image.trim() || save.isPending} onClick={() => save.mutate()}>
          {save.isPending ? 'Pulling and restarting…' : 'Save and redeploy'}
        </Button>
        <a href={url} target="_blank" rel="noreferrer">{url}</a>
      </div>
      <Text size={200}>Redeploy re-pulls the image from the registry, so a new <code>docker push</code> of the same tag is picked up.</Text>
    </Card>
  )
}
