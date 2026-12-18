import { useState } from 'react'
import { useNavigate, useParams, useSearch } from '@tanstack/react-router'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  Button, Checkbox, Field, Input, MessageBar, MessageBarBody, Select, Tab, TabList, Text, Dropdown, Option,
} from '@fluentui/react-components'
import { apis, SchemaProp } from '../api'
import { notify } from '../events'
import { Card, Loading, PageHeader } from '../ui'
import { useMemoryBudget } from './MemoryBudget'
import { ServiceIcon } from '../icons'
import { findService, useServices } from '../services'

const STEPS = ['basics', 'config', 'tags', 'review'] as const

export function CreateWizard() {
  const { ns, rtype } = useParams({ from: '/create/$ns/$rtype' })
  const { rg: presetRg, kind } = useSearch({ from: '/create/$ns/$rtype' })
  const budget = useMemoryBudget()
  const type = `${ns}/${rtype}`
  const nav = useNavigate()
  const qc = useQueryClient()
  const catalog = useServices()
  const groups = useQuery({ queryKey: ['groups'], queryFn: apis.groups })
  const item = findService(catalog.data, type, kind)

  const [step, setStep] = useState<(typeof STEPS)[number]>('basics')
  const [rg, setRg] = useState(presetRg || 'default')
  const [newRg, setNewRg] = useState('')
  const [name, setName] = useState('')
  const [props, setProps] = useState<Record<string, unknown>>({})
  const [tags, setTags] = useState('')
  const [eula, setEula] = useState(false)

  const group = rg === '__new' ? newRg : rg
  const nameOk = /^[A-Za-z0-9][A-Za-z0-9_-]{0,62}$/.test(name)
  const groupOk = /^[A-Za-z0-9][A-Za-z0-9_-]{0,62}$/.test(group)

  const create = useMutation({
    mutationFn: async () => {
      if (rg === '__new') await apis.putGroup(newRg)
      const tagMap = Object.fromEntries(tags.split(',').map(t => t.trim()).filter(Boolean).map(t => t.split('=').map(s => s.trim())).map(([k, v]) => [k, v ?? '']))
      return apis.putResource(group, item!.resource_type, name, { location: 'local', tags: tagMap, properties: { ...props, ...(item!.kind ? { kind: item!.kind } : {}), ...(item!.eula ? { acceptEula: true } : {}) } })
    },
    onSuccess: r => {
      qc.invalidateQueries({ queryKey: ['resources'] }); qc.invalidateQueries({ queryKey: ['groups'] })
      notify('info', `Creating ${name}`, 'Deployment in progress…')
      const p = r.id.split('/').filter(Boolean)
      nav({ to: '/resource/$rg/$ns/$rtype/$name', params: { rg: p[3], ns: p[5], rtype: p[6], name: p[7] }, search: { blade: 'overview' } })
    },
  })

  if (catalog.isLoading) return <Loading />
  if (!item) return <PageHeader title="Unknown service" subtitle={type} />
  const schema = item.schema.properties ?? {}
  const canCreate = nameOk && groupOk && (!item.eula || eula)
  const idx = STEPS.indexOf(step)

  return (
    <>
      <div style={{ padding: '16px 24px 0' }}><ServiceIcon type={item.icon} size={40} /></div>
      <PageHeader title={`Create ${item.title}`} subtitle={item.description} />
      <div style={{ padding: '0 24px 24px', display: 'grid', gap: 16, maxWidth: 760 }}>
        <TabList selectedValue={step} onTabSelect={(_, d) => setStep(d.value as typeof step)}>
          <Tab value="basics">Basics</Tab><Tab value="config">Configuration</Tab><Tab value="tags">Tags</Tab><Tab value="review">Review + create</Tab>
        </TabList>
        <Card>
          {step === 'basics' && (
            <div style={{ display: 'grid', gap: 12 }}>
              <Field label="Resource group" required>
                <Select value={rg} onChange={(_, d) => setRg(d.value)}>
                  {(groups.data ?? []).map(g => <option key={g.name} value={g.name}>{g.name}</option>)}
                  <option value="__new">Create new…</option>
                </Select>
              </Field>
              {rg === '__new' && <Field label="New resource group name" required validationMessage={newRg && !groupOk ? 'Letters, digits, - and _' : undefined}>
                <Input value={newRg} onChange={(_, d) => setNewRg(d.value)} /></Field>}
              <Field label="Name" required validationMessage={name && !nameOk ? 'Use letters, digits, - and _ (max 63)' : undefined}>
                <Input value={name} onChange={(_, d) => setName(d.value)} placeholder="my-resource" />
              </Field>
              <Text size={200}>Estimated memory: ~{item.est_ram_mb} MB while running{budget.totalMb && budget.usedMb + item.est_ram_mb > budget.totalMb * 0.7 ? ` - warning: running resources already use about ${(budget.usedMb / 1024).toFixed(1)} GB of the ${(budget.totalMb / 1024).toFixed(1)} GB available to Docker. Stop something first, or expect swapping.` : ''}</Text>
            </div>
          )}
          {step === 'config' && (
            <div style={{ display: 'grid', gap: 12 }}>
              {Object.keys(schema).length === 0 && <Text>No additional settings.</Text>}
              {Object.entries(schema).map(([k, p]) => (
                <SchemaField key={k} k={k} p={p} value={props[k]} parent={p.enumBy ? ((props[p.enumBy.field] as string) ?? (schema[p.enumBy.field]?.default as string) ?? schema[p.enumBy.field]?.enum?.[0]) : undefined}
                  onChange={v => setProps(s => {
                    const next: Record<string, unknown> = { ...s, [k]: v }
                    for (const [dk, dp] of Object.entries(schema)) if (dp.enumBy?.field === k) delete next[dk] // dependent choice is reset
                    return next
                  })} />
              ))}
            </div>
          )}
          {step === 'tags' && (
            <Field label="Tags" hint="Comma separated name=value pairs, e.g. env=dev, owner=me">
              <Input value={tags} onChange={(_, d) => setTags(d.value)} />
            </Field>
          )}
          {step === 'review' && (
            <div style={{ display: 'grid', gap: 8 }}>
              <Text>Resource group: <b>{group}</b></Text>
              <Text>Name: <b>{name || '—'}</b></Text>
              <Text>Type: <b>{item.title}</b></Text>
              {Object.entries(props).map(([k, v]) => <Text key={k}>{k}: <b>{String(v)}</b></Text>)}
              {item.eula && <Checkbox checked={eula} onChange={(_, d) => setEula(!!d.checked)} label={item.eula} />}
              {!nameOk && <MessageBar intent="warning"><MessageBarBody>Enter a valid name on the Basics tab.</MessageBarBody></MessageBar>}
              {create.error && <MessageBar intent="error"><MessageBarBody>{(create.error as Error).message}</MessageBarBody></MessageBar>}
            </div>
          )}
        </Card>
        <div style={{ display: 'flex', gap: 8 }}>
          {idx > 0 && <Button onClick={() => setStep(STEPS[idx - 1])}>Previous</Button>}
          {idx < STEPS.length - 1
            ? <Button appearance="primary" onClick={() => setStep(STEPS[idx + 1])}>Next</Button>
            : <Button appearance="primary" disabled={!canCreate || create.isPending} onClick={() => create.mutate()}>{create.isPending ? 'Creating…' : 'Create'}</Button>}
        </div>
      </div>
    </>
  )
}

function SchemaField({ k, p, value, parent, onChange }: { k: string; p: SchemaProp; value: unknown; parent?: string; onChange: (v: unknown) => void }) {
  const label = p.title ?? k
  if (p.enumBy) {
    const opts = p.enumBy.values[parent ?? ''] ?? []
    const def = p.enumBy.defaults?.[parent ?? ''] ?? opts[0]
    const v = (value as string) ?? def
    return (
      <Field label={label} hint={p.description}>
        <Dropdown value={v === def ? `${v} (default)` : v} selectedOptions={[v]} onOptionSelect={(_, d) => onChange(d.optionValue)}>
          {opts.map(e => <Option key={e} value={e} text={e}>{e === def ? `${e} (default)` : e}</Option>)}
        </Dropdown>
      </Field>
    )
  }
  if (p.enum) {
    const v = (value as string) ?? (p.default as string) ?? p.enum[0]
    return (
      <Field label={label} hint={p.description}>
        <Dropdown value={v} selectedOptions={[v]} onOptionSelect={(_, d) => onChange(d.optionValue)}>
          {p.enum.map(e => <Option key={e} value={e}>{e}</Option>)}
        </Dropdown>
      </Field>
    )
  }
  if (p.type === 'boolean') return <Checkbox label={label} checked={(value as boolean) ?? (p.default as boolean) ?? false} onChange={(_, d) => onChange(!!d.checked)} />
  return (
    <Field label={label} hint={p.description}>
      <Input type={p.secret ? 'password' : p.type === 'integer' ? 'number' : 'text'} value={String(value ?? p.default ?? '')}
        onChange={(_, d) => onChange(p.type === 'integer' ? Number(d.value) : d.value)} />
    </Field>
  )
}
