import { describe, expect, it } from 'vitest'
import { splitArgs } from './RedisExplorer'

describe('splitArgs', () => {
  it('splits on spaces', () => expect(splitArgs('SET a b')).toEqual(['SET', 'a', 'b']))
  it('keeps quoted values together', () => expect(splitArgs('SET greeting "hello big world"')).toEqual(['SET', 'greeting', 'hello big world']))
  it('supports single quotes and escapes', () => expect(splitArgs(`SET k 'it\\'s'`)).toEqual(['SET', 'k', "it's"]))
})
