/// <reference types="vite/client" />

declare module '*.mjs' {
  export const localeOptions: Array<{ code: string; label: string }>
  export const fallbackLocale: string
  export const supportedLocales: string[]
  export function detectLocale(storage: Storage | undefined, languages: readonly string[]): string
  export function persistLocale(storage: Storage | undefined, locale: string): string
}
