import { Link } from '@tanstack/react-router'
import { useQuery } from '@tanstack/react-query'
import { Text, tokens } from '@fluentui/react-components'
import { apis } from '../api'
import { SamplesCard } from './Samples'
import { MemoryBudgetCard } from './MemoryBudget'
import { ServiceIcon } from '../icons'
import { Card, PageHeader, resourceLink, StatusBadge, friendlyType } from '../ui'

export function Home() {
  const catalog = useQuery({ queryKey: ['catalog'], queryFn: apis.catalog })
  const res = useQuery({ queryKey: ['resources'], queryFn: apis.resources })
  return (
    <>
      <PageHeader title="Welcome to Local Azure Portal" subtitle="Run Azure-style services on this machine. Not affiliated with Microsoft." />
      <div style={{ padding: '8px 24px', display: 'grid', gap: 24 }}>
        <MemoryBudgetCard />
        <SamplesCard />
        <section>
          <Text as="h2" size={500} weight="semibold">Services</Text>
          <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap', marginTop: 8 }}>
            {catalog.data?.map(c => (
              <Link key={c.resource_type} to="/service/$ns/$rtype" params={{ ns: c.resource_type.split('/')[0], rtype: c.resource_type.split('/')[1] }} style={{ textDecoration: 'none', color: 'inherit' }}>
                <Card style={{ width: 150, textAlign: 'center' }}>
                  <div><ServiceIcon type={c.resource_type} size={40} /></div>
                  <Text>{c.title}</Text>
                </Card>
              </Link>
            ))}
          </div>
        </section>
        <section>
          <Text as="h2" size={500} weight="semibold">Recent resources</Text>
          <Card style={{ marginTop: 8, padding: 0 }}>
            {(res.data ?? []).length === 0 && <div style={{ padding: 16 }}><Text>No resources yet. Create one above.</Text></div>}
            {(res.data ?? []).slice(0, 8).map(r => (
              <div key={r.id} style={{ display: 'flex', justifyContent: 'space-between', padding: '8px 16px', borderBottom: `1px solid ${tokens.colorNeutralStroke2}` }}>
                <span style={{ display: 'flex', gap: 8, alignItems: 'center' }}><ServiceIcon type={r.type} /><Link {...resourceLink(r.id)}>{r.name}</Link></span>
                <span style={{ display: 'flex', gap: 12 }}><Text>{friendlyType(r.type)}</Text><StatusBadge r={r} /></span>
              </div>
            ))}
          </Card>
        </section>
      </div>
    </>
  )
}
