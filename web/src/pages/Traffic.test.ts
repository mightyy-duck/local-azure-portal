import { describe, expect, it } from 'vitest'
import { PRESETS, clamp, kb, scaled } from './Traffic'

describe('traffic shaper helpers', () => {
  it('intensity 100 reproduces the preset', () => {
    for (const [n, p] of Object.entries(PRESETS)) expect(scaled(p, 100), n).toEqual(p)
  })
  it('intensity 0 is a calm network and 200 doubles the damage', () => {
    const j = PRESETS['Jammed']
    expect(scaled(j, 0)).toMatchObject({ latencyMs: 0, dropPct: 0, errorPct: 0 })
    expect(scaled(j, 200)).toMatchObject({ latencyMs: 3000, errorPct: 40 })
  })
  it('percentages never exceed 100 and a bandwidth cap stays a cap', () => {
    expect(scaled(PRESETS['Outage'], 200).dropPct).toBe(100)
    expect(scaled(PRESETS['Jammed'], 0).bandwidthKbps).toBeGreaterThanOrEqual(8)
    expect(scaled(PRESETS['Healthy network'], 150).bandwidthKbps).toBe(0)
    expect(clamp(-5)).toBe(0)
  })
  it('formats byte counts', () => {
    expect(kb(10)).toBe('10 B'); expect(kb(2048)).toBe('2.0 KB'); expect(kb(3 * 1048576)).toBe('3.0 MB')
  })
})
