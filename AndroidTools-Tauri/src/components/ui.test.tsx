import React from 'react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { Button, ConfirmDialog, StatusBadge } from './ui'

afterEach(() => cleanup())

describe('ConfirmDialog', () => {
  it('keeps confirm disabled until the explicit risk checkbox is checked', () => {
    const onConfirm = vi.fn()
    const onCancel = vi.fn()
    render(
      <ConfirmDialog
        open
        title="卸载应用"
        message="不可恢复"
        requireCheck="我确认卸载"
        confirmLabel="卸载"
        danger
        onCancel={onCancel}
        onConfirm={onConfirm}
      />,
    )
    const confirm = screen.getByRole('button', { name: '卸载' }) as HTMLButtonElement
    expect(confirm.disabled).toBe(true)
    fireEvent.click(confirm)
    expect(onConfirm).not.toHaveBeenCalled()
    fireEvent.click(screen.getByRole('checkbox'))
    expect(confirm.disabled).toBe(false)
    fireEvent.click(confirm)
    expect(onConfirm).toHaveBeenCalledTimes(1)
  })

  it('calls cancel from the cancel button', () => {
    const onCancel = vi.fn()
    render(<ConfirmDialog open title="t" message="m" onCancel={onCancel} onConfirm={() => undefined} />)
    fireEvent.click(screen.getByRole('button', { name: '取消' }))
    expect(onCancel).toHaveBeenCalled()
  })
})

describe('Button and StatusBadge', () => {
  it('disables button while loading and shows label', () => {
    const onClick = vi.fn()
    render(<Button loading onClick={onClick}>运行</Button>)
    const button = screen.getByRole('button', { name: /运行/ }) as HTMLButtonElement
    expect(button.disabled).toBe(true)
    fireEvent.click(button)
    expect(onClick).not.toHaveBeenCalled()
  })

  it('renders custom badge label', () => {
    render(<StatusBadge status="partial" label="部分成功" />)
    expect(screen.getByText('部分成功')).toBeInTheDocument()
  })
})
