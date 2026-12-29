<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { localeOptions, setLocale } from '../i18n'

const { locale, t } = useI18n()
const isLoggedIn = ref(false)
const isAdmin = ref(false)
const userEmail = ref<string | null>(null)
const loggingOut = ref(false)
const mobileOpen = ref(false)

const selectedLocale = computed({
  get: () => locale.value,
  set: (value: string) => setLocale(value),
})

const loginUrl = '/login?returnUrl=%2Fsmart-home'
const SSO_TRIED_KEY = 'passi_web_sso_tried'

async function loadSession() {
  try {
    fetch('/api/analytics/session', { cache: 'no-store', credentials: 'same-origin' })
      .then((r) => (r.ok ? r.json() : null))
      .then((d) => {
        if (d && d.isAdmin === true) isAdmin.value = true
      })
      .catch(() => {})
    const res = await fetch('/api/smarthome/session', { cache: 'no-store', credentials: 'same-origin' })
    if (res.ok) {
      const data = await res.json() as { authenticated?: boolean; email?: string | null }
      isLoggedIn.value = data.authenticated === true
      userEmail.value = data.email ?? null
    } else {
      const fallback = await fetch('/api/UserLoggedIn', { cache: 'no-store', credentials: 'same-origin' })
      if (fallback.ok) {
        isLoggedIn.value = (await fallback.json()) === true
      }
    }
    if (isLoggedIn.value) {
      try {
        sessionStorage.removeItem(SSO_TRIED_KEY)
      } catch {
        // ignore storage errors
      }
    } else {
      let alreadyTried = false
      try {
        alreadyTried = sessionStorage.getItem(SSO_TRIED_KEY) === '1'
      } catch {
        alreadyTried = false
      }
      if (!alreadyTried) {
        const ssoRes = await fetch('/openidc/api/sso-status', { cache: 'no-store', credentials: 'include' }).catch(() => null)
        if (ssoRes && ssoRes.ok) {
          const sso = await ssoRes.json().catch(() => null)
          if (sso?.authenticated === true) {
            try {
              sessionStorage.setItem(SSO_TRIED_KEY, '1')
            } catch {
              // ignore storage errors
            }
            window.location.assign(loginUrl)
            return
          }
        }
      }
    }
  } catch {
    isLoggedIn.value = false
  }
}

function logout() {
  if (loggingOut.value) return
  loggingOut.value = true
  try {
    sessionStorage.removeItem(SSO_TRIED_KEY)
    sessionStorage.removeItem('passi_mailer_sso_tried')
  } catch {
    // ignore storage errors
  }
  const form = document.createElement('form')
  form.method = 'POST'
  form.action = '/openidc/slo'
  const input = document.createElement('input')
  input.type = 'hidden'
  input.name = 'return_url'
  input.value = '/'
  form.appendChild(input)
  document.body.appendChild(form)
  form.submit()
}

onMounted(() => {
  void loadSession()
  try {
    if (typeof navigator !== 'undefined' && navigator.sendBeacon) {
      const payload = JSON.stringify({
        app: 'smarthome',
        path: window.location.pathname || '/smart-home',
        referrer: document.referrer || null,
      })
      navigator.sendBeacon('/api/analytics/collect', new Blob([payload], { type: 'application/json' }))
    }
  } catch {
    // ignore beacon errors
  }
})
</script>

<template>
  <header class="passi-eco-bar" aria-label="Passi Ecosystem">
    <div class="passi-eco-inner">
      <div class="passi-eco-left">
        <a href="/" class="passi-eco-brand">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 10a2 2 0 0 0-2 2c0 1.02-.1 2.51-.26 4"/><path d="M14 13.12c0 2.38 0 6.38-1 8.88"/><path d="M17.29 21.02c.12-.6.43-2.3.5-3.02"/><path d="M2 12a10 10 0 0 1 18-6"/><path d="M2 16h.01"/><path d="M21.8 16c.2-2 .131-5.354 0-6"/><path d="M5 19.5C5.5 18 6 15 6 12a6 6 0 0 1 .34-2"/><path d="M8.65 22c.21-.66.45-1.32.57-2"/><path d="M9 6.8a6 6 0 0 1 9 5.2v2"/></svg>
          <span>Passi</span>
        </a>
        <nav class="passi-eco-nav" :class="{ open: mobileOpen }" aria-label="Passi Services">
          <a href="/" class="passi-eco-link">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 12 2 2 4-4"/></svg>
            <span>{{ t('header.passi') }}</span>
          </a>
          <a href="/smart-home" class="passi-eco-link active" aria-current="page">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m3 9 9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><polyline points="9 22 9 12 15 12 15 22"/></svg>
            <span>{{ t('header.smartHome') }}</span>
          </a>
          <a href="https://finance.passi.cloud/" class="passi-eco-link">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 7V4a1 1 0 0 0-1-1H5a2 2 0 0 0 0 4h15a1 1 0 0 1 1 1v4h-3a2 2 0 0 0 0 4h3a1 1 0 0 0 1-1v-2a1 1 0 0 0-1-1"/><path d="M3 5v14a2 2 0 0 0 2 2h15a1 1 0 0 0 1-1v-4"/></svg>
            <span>{{ t('header.finance') }}</span>
          </a>
          <a href="/webmail" class="passi-eco-link">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect width="20" height="16" x="2" y="4" rx="2"/><path d="m22 7-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7"/></svg>
            <span>{{ t('header.mail') }}</span>
          </a>
          <a v-if="isAdmin" href="/analytics" class="passi-eco-link">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="18" y1="20" x2="18" y2="10"/><line x1="12" y1="20" x2="12" y2="4"/><line x1="6" y1="20" x2="6" y2="14"/></svg>
            <span>Analytics</span>
          </a>
        </nav>
      </div>

      <div class="passi-eco-right">
        <span v-if="userEmail" class="passi-eco-user">{{ userEmail }}</span>
        <label class="visually-hidden" for="passi-locale-select">{{ t('header.language') }}</label>
        <select id="passi-locale-select" v-model="selectedLocale" class="passi-eco-select" :aria-label="t('header.language')">
          <option v-for="opt in localeOptions" :key="opt.code" :value="opt.code">{{ opt.label }}</option>
        </select>
        <a v-if="!isLoggedIn" :href="loginUrl" class="passi-eco-auth">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/><polyline points="10 17 15 12 10 7"/><line x1="15" y1="12" x2="3" y2="12"/></svg>
          <span>{{ t('header.login') }}</span>
        </a>
        <button v-else type="button" class="passi-eco-auth" :disabled="loggingOut" @click="logout">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg>
          <span>{{ t('header.logout') }}</span>
        </button>
        <button
          type="button"
          class="passi-eco-toggle"
          :aria-expanded="mobileOpen"
          aria-label="Toggle navigation"
          @click="mobileOpen = !mobileOpen"
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="3" y1="6" x2="21" y2="6"/><line x1="3" y1="12" x2="21" y2="12"/><line x1="3" y1="18" x2="21" y2="18"/></svg>
        </button>
      </div>
    </div>
  </header>
</template>

<style scoped>
.passi-eco-bar {
  position: sticky;
  top: 0;
  z-index: 1050;
  width: 100%;
  background: #181c22;
  color: #f8f9fa;
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.16);
  font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif;
  line-height: 1.4;
  box-sizing: border-box;
}
.passi-eco-inner {
  width: 100%;
  max-width: 1320px;
  margin: 0 auto;
  min-height: 52px;
  padding: 0.4rem 1rem;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  flex-wrap: wrap;
  box-sizing: border-box;
}
.passi-eco-left {
  display: flex;
  align-items: center;
  gap: 1rem;
  flex-wrap: wrap;
}
.passi-eco-brand {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  color: #ffffff;
  text-decoration: none;
  font-weight: 700;
  font-size: 1.15rem;
  letter-spacing: -0.01em;
}
.passi-eco-nav {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  flex-wrap: wrap;
}
.passi-eco-link {
  display: inline-flex;
  align-items: center;
  gap: 0.38rem;
  padding: 0.32rem 0.65rem;
  border-radius: 6px;
  color: rgba(255, 255, 255, 0.76);
  text-decoration: none;
  font-size: 0.875rem;
  font-weight: 500;
  transition: background-color 0.15s ease, color 0.15s ease;
}
.passi-eco-link:hover {
  color: #ffffff;
  background: rgba(255, 255, 255, 0.1);
}
.passi-eco-link.active {
  color: #ffffff;
  background: rgba(255, 255, 255, 0.16);
  font-weight: 600;
}
.passi-eco-right {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  margin-left: auto;
}
.passi-eco-user {
  font-size: 0.82rem;
  color: rgba(255, 255, 255, 0.72);
  max-width: 200px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.passi-eco-select {
  background: rgba(255, 255, 255, 0.09);
  color: #ffffff;
  border: 1px solid rgba(255, 255, 255, 0.2);
  border-radius: 6px;
  padding: 0.26rem 0.5rem;
  font-size: 0.82rem;
  min-height: 32px;
}
.passi-eco-select option {
  color: #162335;
  background: #ffffff;
}
.passi-eco-auth {
  display: inline-flex;
  align-items: center;
  gap: 0.38rem;
  min-height: 32px;
  padding: 0.26rem 0.68rem;
  border-radius: 6px;
  border: 1px solid rgba(255, 255, 255, 0.28);
  background: transparent;
  color: #ffffff;
  text-decoration: none;
  font-size: 0.82rem;
  font-weight: 500;
  cursor: pointer;
}
.passi-eco-auth:hover {
  background: rgba(255, 255, 255, 0.12);
  color: #ffffff;
}
.passi-eco-toggle {
  display: none;
  align-items: center;
  justify-content: center;
  min-height: 32px;
  padding: 0.25rem 0.5rem;
  border-radius: 6px;
  border: 1px solid rgba(255, 255, 255, 0.24);
  background: transparent;
  color: #ffffff;
  cursor: pointer;
}
@media (max-width: 991.98px) {
  .passi-eco-user {
    display: none;
  }
}
@media (max-width: 767.98px) {
  .passi-eco-toggle {
    display: inline-flex;
  }
  .passi-eco-nav {
    display: none;
    width: 100%;
    order: 3;
    padding-top: 0.35rem;
  }
  .passi-eco-nav.open {
    display: flex;
  }
  .passi-eco-left {
    width: 100%;
    justify-content: space-between;
  }
}
</style>
