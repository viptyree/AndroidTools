import { describe, expect, it } from 'vitest'
import { basename, cls, dirname, formatBytes, joinPath, statusTone } from './format'
import { portCompatible } from './workflowGraph'

describe('format helpers', () => {
  it('formats bytes with binary units', () => {
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(1023)).toBe('1023 B')
    expect(formatBytes(1024)).toBe('1.0 KB')
    expect(formatBytes(1024 * 1024 * 5)).toBe('5.0 MB')
    expect(formatBytes(undefined)).toBe('—')
  })

  it('handles paths with spaces and trailing slashes', () => {
    expect(basename('/sdcard/a b/照片.png')).toBe('照片.png')
    expect(basename('/sdcard/照片/')).toBe('照片')
    expect(dirname('/sdcard/a b/照片.png')).toBe('/sdcard/a b')
    expect(joinPath('/sdcard/', 'x')).toBe('/sdcard/x')
    expect(joinPath('/', 'x')).toBe('/x')
  })

  it('maps statuses to semantic tones', () => {
    expect(statusTone('success')).toBe('success')
    expect(statusTone('partial')).toBe('warning')
    expect(statusTone('failed')).toBe('danger')
    expect(statusTone('running')).toBe('primary')
  })

  it('joins class names', () => {
    expect(cls('a', false, undefined, 'b')).toBe('a b')
  })
})

describe('workflow port type matrix', () => {
  it('accepts equal types and any', () => {
    expect(portCompatible('apk', 'apk')).toBe(true)
    expect(portCompatible('json', 'any')).toBe(true)
    expect(portCompatible('device', 'device')).toBe(true)
    expect(portCompatible('artifact', 'apk')).toBe(true)
  })

  it('rejects incompatible types', () => {
    expect(portCompatible('device', 'apk')).toBe(false)
    expect(portCompatible('json', 'apk')).toBe(false)
    expect(portCompatible('string', 'device')).toBe(false)
  })
})
