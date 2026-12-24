import React from 'react'
import { afterEach, describe, expect, it } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import TaskPanel from './TaskPanel'
import { useAppStore } from '../stores/appStore'

afterEach(() => {
  cleanup()
  useAppStore.setState({ bottomOpen: false, selectedTaskId: null, tasks: [], taskEvents: {}, logs: [], toasts: [] })
})

describe('TaskPanel', () => {
  it('renders without a "getSnapshot should be cached" infinite loop when collapsed', () => {
    render(<TaskPanel />)
    expect(screen.getByText('任务与输出')).toBeInTheDocument()
  })

  it('expands to an honest empty state', () => {
    render(<TaskPanel />)
    fireEvent.click(screen.getByText('任务与输出'))
    expect(screen.getByText('暂无任务记录。')).toBeInTheDocument()
  })
})
