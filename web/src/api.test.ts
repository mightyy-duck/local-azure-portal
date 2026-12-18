import { describe, expect, it } from 'vitest'
import { parseId } from './api'
import { resourceLink, friendlyType } from './ui'

describe('resource ids', () => {
  const id = '/subscriptions/s/resourceGroups/rg1/providers/Microsoft.Cache/redis/c1'
  it('parses ARM ids', () => {
    expect(parseId(id)).toEqual({ rg: 'rg1', ns: 'Microsoft.Cache', rtype: 'redis', name: 'c1', type: 'Microsoft.Cache/redis' })
  })
  it('builds route params', () => {
    expect(resourceLink(id).params).toEqual({ rg: 'rg1', ns: 'Microsoft.Cache', rtype: 'redis', name: 'c1' })
    expect(friendlyType('Microsoft.Cache/redis')).toBe('Redis')
    expect(friendlyType('Microsoft.DocumentDB/databaseAccounts')).toBe('Azure Cosmos DB account')
  })
})
