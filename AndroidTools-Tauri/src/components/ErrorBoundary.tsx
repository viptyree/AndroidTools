import React from 'react'

export default class ErrorBoundary extends React.Component<{ children: React.ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null }
  static getDerivedStateFromError(error: Error) {
    return { error }
  }
  render() {
    if (this.state.error) {
      return (
        <div className="flex h-full items-center justify-center p-8">
          <div className="max-w-xl rounded-lg border border-danger/40 bg-panel p-5">
            <h2 className="text-[15px] font-semibold text-danger">界面渲染出错</h2>
            <pre className="mono mt-2 max-h-64 overflow-auto whitespace-pre-wrap text-[12px]">
              {this.state.error.message}
              {'\n'}
              {this.state.error.stack}
            </pre>
            <button className="mt-3 rounded-md bg-primary px-3 py-1.5 text-[12px] text-white" onClick={() => this.setState({ error: null })}>
              重试渲染
            </button>
          </div>
        </div>
      )
    }
    return this.props.children
  }
}
