import { describe, expect, it } from 'vitest'
import { fitScale, readDisplayedViewport, readViewport } from './viewport'

describe('viewport fit', () => {
  it('ignores the zero viewport reported while minimized or asleep', () => {
    expect(readViewport(0, 0)).toBeNull()
    expect(readViewport(0, 128)).toBeNull()
    expect(readViewport(128, 0)).toBeNull()
    expect(readViewport(Number.NaN, 128)).toBeNull()
    expect(readViewport(Number.POSITIVE_INFINITY, 128)).toBeNull()
  })

  it('uses the visual viewport when layout and visual viewport differ', () => {
    expect(readDisplayedViewport(192, 192, { width: 91, height: 91 })).toEqual({ w: 91, h: 91 })
    expect(readDisplayedViewport(192, 192)).toEqual({ w: 192, h: 192 })
  })

  it('ignores a zero visual viewport instead of trusting the layout size', () => {
    expect(readDisplayedViewport(192, 192, { width: 0, height: 0 })).toBeNull()
    expect(readDisplayedViewport(192, 192, { width: 91, height: 0 })).toBeNull()
  })

  it('keeps a valid smaller viewport instead of falling back to 1', () => {
    expect(readViewport(91, 91)).toEqual({ w: 91, h: 91 })
    expect(fitScale({ w: 91, h: 91 }, 128, 128)).toBeCloseTo(91 / 128)
  })

  it('does not enlarge the pet when the viewport is bigger than the surface', () => {
    expect(fitScale({ w: 192, h: 192 }, 128, 128)).toBe(1)
    expect(fitScale({ w: 420, h: 620 }, 200, 260)).toBe(1)
  })

  it('returns 1 for a missing viewport or an unusable surface', () => {
    expect(fitScale(null, 128, 128)).toBe(1)
    expect(fitScale({ w: 91, h: 91 }, 0, 128)).toBe(1)
    expect(fitScale({ w: 91, h: 91 }, 128, 0)).toBe(1)
  })
})
