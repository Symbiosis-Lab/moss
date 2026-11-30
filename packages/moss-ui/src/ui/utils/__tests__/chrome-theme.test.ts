import { describe, test, expect } from 'vitest'
import { effectiveChromeTheme } from '../chrome-theme'

describe('effectiveChromeTheme', () => {
  test('cream backdrop -> light chrome (dark glyphs)', () => {
    expect(effectiveChromeTheme('#faf8f5', null)).toBe('light')
    expect(effectiveChromeTheme('#F4EDE3', null)).toBe('light')
  })
  test('dark backdrop -> dark chrome (light glyphs)', () => {
    expect(effectiveChromeTheme('#1a1816', null)).toBe('dark')
    expect(effectiveChromeTheme('#111111', null)).toBe('dark')
  })
  test('light gray outside dead-band -> light directly', () => {
    // #aaaaaa luminance ~0.40 > 0.239 (THRESHOLD 0.179 + DEAD_BAND 0.06) -> light
    expect(effectiveChromeTheme('#aaaaaa', null)).toBe('light')
  })
  test('null/unparseable -> null (caller mirrors intended theme)', () => {
    expect(effectiveChromeTheme(null, 'dark')).toBeNull()
    expect(effectiveChromeTheme('', 'dark')).toBeNull()
    expect(effectiveChromeTheme('not a colour', 'light')).toBeNull()
  })
  test('reads every CSS colour syntax, not only hex and rgb()', () => {
    expect(effectiveChromeTheme('hsl(0 0% 0%)', 'light')).toBe('dark')
    expect(effectiveChromeTheme('rgb(100% 100% 100%)', 'dark')).toBe('light')
    expect(effectiveChromeTheme('ivory', 'dark')).toBe('light')
    expect(effectiveChromeTheme('oklch(0.2 0.02 250)', 'light')).toBe('dark')
  })
  test('rgb() and rgba() as getComputedStyle writes them', () => {
    expect(effectiveChromeTheme('rgb(250, 248, 245)', null)).toBe('light')
    expect(effectiveChromeTheme('rgba(0, 0, 0, 1)', null)).toBe('dark')
  })
  test('hysteresis: inside dead-band keeps previous', () => {
    // L(#767676) ~ 0.181, inside dead-band [0.119, 0.239] -> keep previous
    expect(effectiveChromeTheme('#767676', 'dark')).toBe('dark')
    expect(effectiveChromeTheme('#767676', 'light')).toBe('light')
  })
  test('inside dead-band with no previous -> luminance tie-break', () => {
    // L(#767676) ~ 0.181 >= 0.179 -> light when previous is null
    expect(effectiveChromeTheme('#767676', null)).toBe('light')
  })
})
