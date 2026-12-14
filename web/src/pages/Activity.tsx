import { useQuery } from '@tanstack/react-query'
import { Badge, Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow } from '@fluentui/react-components'
import { apis } from '../api'
import { Card, Loading, PageHeader } from '../ui'

export function Activity() {
  const { data, isLoading } = useQuery({ queryKey: ['operations'], queryFn: apis.operations })
  if (isLoading) return <Loading />
  return (
    <>
      <PageHeader title="Activity log" />
      <div style={{ padding: '0 24px 24px' }}>
        <Card style={{ padding: 0 }}>
          <Table aria-label="Activity log">
            <TableHeader><TableRow><TableHeaderCell>Time</TableHeaderCell><TableHeaderCell>Operation</TableHeaderCell><TableHeaderCell>Resource</TableHeaderCell><TableHeaderCell>Status</TableHeaderCell><TableHeaderCell>Message</TableHeaderCell></TableRow></TableHeader>
            <TableBody>
              {(data ?? []).map(o => (
                <TableRow key={o.id}>
                  <TableCell>{new Date(o.started).toLocaleString()}</TableCell>
                  <TableCell>{o.kind}</TableCell>
                  <TableCell>{o.resource_id.split('/').pop()}</TableCell>
                  <TableCell><Badge appearance="tint" color={o.status === 'Succeeded' ? 'success' : o.status === 'Failed' ? 'danger' : 'warning'}>{o.status}</Badge></TableCell>
                  <TableCell>{o.status === 'Failed' ? o.message : ''}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Card>
      </div>
    </>
  )
}
