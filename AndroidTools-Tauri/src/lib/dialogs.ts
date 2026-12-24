import { open, save } from '@tauri-apps/plugin-dialog'

export async function pickFile(title: string, filters?: { name: string; extensions: string[] }[]): Promise<string | null> {
  const res = await open({ title, multiple: false, directory: false, filters })
  return typeof res === 'string' ? res : null
}

export async function pickFiles(title: string, filters?: { name: string; extensions: string[] }[]): Promise<string[]> {
  const res = await open({ title, multiple: true, directory: false, filters })
  if (!res) return []
  return Array.isArray(res) ? res : [res]
}

export async function pickDirectory(title: string, defaultPath?: string): Promise<string | null> {
  const res = await open({ title, multiple: false, directory: true, defaultPath })
  return typeof res === 'string' ? res : null
}

export async function pickSavePath(title: string, defaultPath?: string): Promise<string | null> {
  const res = await save({ title, defaultPath })
  return typeof res === 'string' ? res : null
}
