import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { Button, MessageBar, MessageBarBody, Text } from '@fluentui/react-components'
import { Trash2, RefreshCw } from 'lucide-react'
import { api, dataCall, type Resource } from '../api'
import { notify } from '../events'
import { Card } from '../ui'

interface Repo { name: string; tags: string[] }

export default function RegistryRepos({ resource: r }: { resource: Resource }) {
  const qc = useQueryClient()
  const key = ['registry-repos', r.id]
  const repos = useQuery({ queryKey: key, queryFn: () => dataCall<{ repositories: Repo[] }>(r, 'repositories') })
  const login = (r.properties.loginServer as string) ?? 'localhost:5000'
  const del = useMutation({
    mutationFn: ({ repo, tag }: { repo: string; tag: string }) => api(`${r.id}/data/tag?repo=${encodeURIComponent(repo)}&tag=${encodeURIComponent(tag)}`, { method: 'DELETE' }),
    onSuccess: () => { notify('success', 'Tag deleted', ''); qc.invalidateQueries({ queryKey: key }) },
    onError: (e: Error) => notify('error', 'Could not delete tag', e.message),
  })
  const list = (repos.data?.repositories ?? []).filter((x) => x.tags.length > 0)
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 12, maxWidth: 820 }}>
      <Card style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 6 }}>
        <Text weight="semibold" size={400}>Push an image</Text>
        <code>docker tag myapp:latest {login}/myapp:v1</code>
        <code>docker push {login}/myapp:v1</code>
        <Text size={200}>Login server <b>{login}</b>. No sign-in is needed locally (full access); access control comes later. Works offline once the registry image is pulled.</Text>
      </Card>
      <Card style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 8 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between' }}>
          <Text weight="semibold" size={400}>Repositories</Text>
          <Button icon={<RefreshCw />} onClick={() => repos.refetch()}>Refresh</Button>
        </div>
        {repos.isError && <MessageBar intent="error"><MessageBarBody>{(repos.error as Error).message}</MessageBarBody></MessageBar>}
        {!repos.isLoading && list.length === 0 && <Text>No images yet. Push one with the commands above.</Text>}
        {list.map((repo) => (
          <div key={repo.name} style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 4 }}>
            <b>{repo.name}</b>
            {repo.tags.map((t) => (
              <div key={t} style={{ display: 'flex', gap: 8, alignItems: 'center', paddingLeft: 12 }}>
                <code style={{ flex: 1 }}>{login}/{repo.name}:{t}</code>
                <Button size="small" icon={<Trash2 />} aria-label={`Delete ${repo.name}:${t}`} onClick={() => del.mutate({ repo: repo.name, tag: t })} />
              </div>
            ))}
          </div>
        ))}
      </Card>
    </div>
  )
}
