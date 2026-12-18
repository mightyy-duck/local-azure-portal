import { useState } from 'react'
import { Link, useSearch } from '@tanstack/react-router'
import { Input, Text, tokens } from '@fluentui/react-components'
import { useServices } from '../services'
import { Card, Loading, PageHeader } from '../ui'
import { ServiceIcon } from '../icons'

export function Marketplace() {
  const { data, isLoading } = useServices()
  const { rg } = useSearch({ from: '/create' })
  const [q, setQ] = useState('')
  if (isLoading) return <Loading />
  const items = (data ?? []).filter(c => (c.title + c.description + c.category).toLowerCase().includes(q.toLowerCase()))
  const cats = [...new Set(items.map(i => i.category))].sort()
  return (
    <>
      <PageHeader title="Create a resource" subtitle="Pick a service to run locally." />
      <div style={{ padding: '8px 24px 24px', display: 'grid', gridTemplateColumns: 'minmax(0, 1fr)', gap: 20 }}>
        <Input placeholder="Search services" value={q} onChange={(_, d) => setQ(d.value)} style={{ maxWidth: 420 }} />
        {cats.map(cat => (
          <section key={cat}>
            <Text as="h2" size={400} weight="semibold">{cat}</Text>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))', gap: 12, marginTop: 8 }}>
              {items.filter(i => i.category === cat).map(c => (
                <Link key={c.key} to="/create/$ns/$rtype" params={{ ns: c.resource_type.split('/')[0], rtype: c.resource_type.split('/')[1] }} search={{ rg, kind: c.kind ?? '' }} style={{ textDecoration: 'none', color: 'inherit', display: 'flex' }}>
                  <Card style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}><ServiceIcon type={c.icon} size={32} /><Text weight="semibold">{c.title}</Text></div>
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
