import { useState } from 'react'
import { Link } from '@tanstack/react-router'
import { useQuery } from '@tanstack/react-query'
import { Input, Text, tokens } from '@fluentui/react-components'
import { apis } from '../api'
import { Card, Loading, PageHeader } from '../ui'

export function Marketplace() {
  const { data, isLoading } = useQuery({ queryKey: ['catalog'], queryFn: apis.catalog })
  const [q, setQ] = useState('')
  if (isLoading) return <Loading />
  const items = (data ?? []).filter(c => (c.title + c.description + c.category).toLowerCase().includes(q.toLowerCase()))
  const cats = [...new Set(items.map(i => i.category))].sort()
  return (
    <>
      <PageHeader title="Create a resource" subtitle="Pick a service to run locally." />
      <div style={{ padding: '8px 24px', display: 'grid', gap: 16 }}>
        <Input placeholder="Search services" value={q} onChange={(_, d) => setQ(d.value)} style={{ maxWidth: 420 }} />
        {cats.map(cat => (
          <section key={cat}>
            <Text as="h2" size={400} weight="semibold">{cat}</Text>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))', gap: 12, marginTop: 8 }}>
              {items.filter(i => i.category === cat).map(c => (
                <Link key={c.resource_type} to="/create/$ns/$rtype" params={{ ns: c.resource_type.split('/')[0], rtype: c.resource_type.split('/')[1] }} style={{ textDecoration: 'none', color: 'inherit' }}>
                  <Card style={{ height: '100%' }}>
                    <Text weight="semibold" block>{c.title}</Text>
                    <Text size={200} style={{ color: tokens.colorNeutralForeground3 }} block>{c.description}</Text>
                    <Text size={100} style={{ color: tokens.colorNeutralForeground3 }}>~{c.est_ram_mb} MB RAM</Text>
                  </Card>
                </Link>
              ))}
            </div>
          </section>
        ))}
      </div>
    </>
  )
}
