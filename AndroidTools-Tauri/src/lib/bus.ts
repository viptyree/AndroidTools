type Handler = (payload: any) => void

const handlers = new Map<string, Set<Handler>>()

export function onBus(event: string, handler: Handler): () => void {
  if (!handlers.has(event)) handlers.set(event, new Set())
  handlers.get(event)!.add(handler)
  return () => {
    handlers.get(event)?.delete(handler)
  }
}

export function emitBus(event: string, payload: any) {
  handlers.get(event)?.forEach((h) => {
    try {
      h(payload)
    } catch (e) {
      console.error('bus handler error', e)
    }
  })
}
