export function portCompatible(a: string, b: string): boolean {
  return a === b || a === 'any' || b === 'any' || (a === 'apk' && b === 'artifact') || (a === 'artifact' && b === 'apk')
}
