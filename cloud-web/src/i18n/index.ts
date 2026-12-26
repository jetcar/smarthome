import { createI18n } from 'vue-i18n'
import {
  detectLocale,
  fallbackLocale,
  localeOptions,
  persistLocale,
  supportedLocales,
} from './locale.mjs'

const messages = {
  en: {
    header: {
      passi: 'Passi',
      smartHome: 'SmartHome',
      finance: 'Finance',
      mail: 'Mail',
      language: 'Language',
      login: 'Sign in',
      logout: 'Sign out',
    },
    footer: {
      tagline: 'Passwordless security & privacy-first cloud services',
    },
  },
  et: {
    header: {
      passi: 'Passi',
      smartHome: 'SmartHome',
      finance: 'Finance',
      mail: 'Mail',
      language: 'Keel',
      login: 'Logi sisse',
      logout: 'Logi välja',
    },
    footer: {
      tagline: 'Paroolivaba turvalisus ja privaatsuskesksed pilveteenused',
    },
  },
  ru: {
    header: {
      passi: 'Passi',
      smartHome: 'SmartHome',
      finance: 'Finance',
      mail: 'Mail',
      language: 'Язык',
      login: 'Войти',
      logout: 'Выйти',
    },
    footer: {
      tagline: 'Беспарольная защита и облачные сервисы экосистемы Passi',
    },
  },
  de: {
    header: {
      passi: 'Passi',
      smartHome: 'SmartHome',
      finance: 'Finance',
      mail: 'Mail',
      language: 'Sprache',
      login: 'Anmelden',
      logout: 'Abmelden',
    },
    footer: {
      tagline: 'Passwortlose Sicherheit & Cloud-Dienste von Passi',
    },
  },
  fr: {
    header: {
      passi: 'Passi',
      smartHome: 'SmartHome',
      finance: 'Finance',
      mail: 'Mail',
      language: 'Langue',
      login: 'Connexion',
      logout: 'Déconnexion',
    },
    footer: {
      tagline: 'Sécurité sans mot de passe et services cloud Passi',
    },
  },
  es: {
    header: {
      passi: 'Passi',
      smartHome: 'SmartHome',
      finance: 'Finance',
      mail: 'Mail',
      language: 'Idioma',
      login: 'Iniciar sesión',
      logout: 'Cerrar sesión',
    },
    footer: {
      tagline: 'Seguridad sin contraseñas y servicios en la nube Passi',
    },
  },
}

const browserLanguages = typeof navigator === 'undefined'
  ? []
  : [...(navigator.languages || []), navigator.language]

const storage = (() => {
  if (typeof window === 'undefined') return undefined
  try {
    return window.localStorage
  } catch {
    return undefined
  }
})()

const initialLocale = detectLocale(storage, browserLanguages)

export const i18n = createI18n({
  legacy: false,
  locale: initialLocale,
  fallbackLocale,
  messages,
})

export function setLocale(locale: string) {
  const nextLocale = persistLocale(storage, locale)
  i18n.global.locale.value = nextLocale as typeof i18n.global.locale.value
  if (typeof document !== 'undefined') document.documentElement.lang = nextLocale
}

if (typeof document !== 'undefined') document.documentElement.lang = initialLocale

export { fallbackLocale, localeOptions, supportedLocales }
