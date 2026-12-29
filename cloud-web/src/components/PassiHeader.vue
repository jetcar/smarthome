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
      return
    }
    const fallback = await fetch('/api/UserLoggedIn', { cache: 'no-store', credentials: 'same-origin' })
    if (fallback.ok) {
      isLoggedIn.value = (await fallback.json()) === true
    }
  } catch {
    isLoggedIn.value = false
  }
}

async function logout() {
  if (loggingOut.value) return
  loggingOut.value = true
  try {
    const ctxResp = await fetch('/api/news/context', { cache: 'no-store', credentials: 'same-origin' })
    if (ctxResp.ok) {
      const ctx = await ctxResp.json()
      if (ctx.csrfToken && ctx.csrfHeaderName) {
        await fetch('/logout', {
          method: 'POST',
          credentials: 'same-origin',
          headers: { [ctx.csrfHeaderName]: ctx.csrfToken },
        })
      }
    }
  } catch {
    // Redirect to root even if network request fails
  } finally {
    isLoggedIn.value = false
    userEmail.value = null
    window.location.assign('/')
  }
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
  <header class="passi-eco-header">
    <div class="passi-eco-inner container">
      <div class="passi-eco-left">
        <a href="/" class="passi-eco-brand">
          <i class="bi bi-fingerprint" aria-hidden="true"></i>
          <span>Passi</span>
        </a>
        <nav class="passi-eco-nav" :class="{ open: mobileOpen }" aria-label="Passi Ecosystem">
          <a href="/" class="passi-eco-link">
            <i class="bi bi-shield-check" aria-hidden="true"></i>
            <span>{{ t('header.passi') }}</span>
          </a>
          <a href="/smart-home" class="passi-eco-link active" aria-current="page">
            <i class="bi bi-house-heart" aria-hidden="true"></i>
            <span>{{ t('header.smartHome') }}</span>
          </a>
          <a href="https://finance.passi.cloud/" class="passi-eco-link">
            <i class="bi bi-wallet2" aria-hidden="true"></i>
            <span>{{ t('header.finance') }}</span>
          </a>
          <a href="/webmail" class="passi-eco-link">
            <i class="bi bi-envelope-at" aria-hidden="true"></i>
            <span>{{ t('header.mail') }}</span>
          </a>
          <a v-if="isAdmin" href="/analytics" class="passi-eco-link">
            <i class="bi bi-bar-chart-line" aria-hidden="true"></i>
            <span>Analytics</span>
          </a>
        </nav>
      </div>

      <div class="passi-eco-right">
        <span v-if="userEmail" class="passi-eco-user d-none d-lg-inline">{{ userEmail }}</span>
        <label class="visually-hidden" for="passi-locale-select">{{ t('header.language') }}</label>
        <select id="passi-locale-select" v-model="selectedLocale" class="passi-eco-select" :aria-label="t('header.language')">
          <option v-for="opt in localeOptions" :key="opt.code" :value="opt.code">{{ opt.label }}</option>
        </select>
        <a v-if="!isLoggedIn" :href="loginUrl" class="passi-eco-auth">
          <i class="bi bi-box-arrow-in-right" aria-hidden="true"></i>
          <span>{{ t('header.login') }}</span>
        </a>
        <button v-else type="button" class="passi-eco-auth" :disabled="loggingOut" @click="logout">
          <i class="bi bi-box-arrow-right" aria-hidden="true"></i>
          <span>{{ t('header.logout') }}</span>
        </button>
        <button
          type="button"
          class="passi-eco-toggle d-md-none"
          :aria-expanded="mobileOpen"
          aria-label="Toggle navigation"
          @click="mobileOpen = !mobileOpen"
        >
          <i class="bi" :class="mobileOpen ? 'bi-x-lg' : 'bi-list'" aria-hidden="true"></i>
        </button>
      </div>
    </div>
  </header>
</template>

<style scoped>
.passi-eco-header {
  position: sticky;
  top: 0;
  z-index: 1000;
  background: #181c22;
  color: #f8f9fa;
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.16);
}
.passi-eco-inner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  min-height: 52px;
  padding-top: 0.4rem;
  padding-bottom: 0.4rem;
  flex-wrap: wrap;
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
  font-size: 1.2rem;
  letter-spacing: -0.01em;
}
.passi-eco-nav {
  display: flex;
  align-items: center;
  gap: 0.3rem;
}
.passi-eco-link {
  display: inline-flex;
  align-items: center;
  gap: 0.4rem;
  padding: 0.35rem 0.7rem;
  border-radius: 7px;
  color: rgba(255, 255, 255, 0.74);
  text-decoration: none;
  font-size: 0.875rem;
  font-weight: 500;
  transition: background-color 0.15s ease, color 0.15s ease;
}
.passi-eco-link:hover {
  color: #ffffff;
  background: rgba(255, 255, 255, 0.09);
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
  font-size: 0.8rem;
  color: rgba(255, 255, 255, 0.65);
  margin-right: 0.25rem;
}
.passi-eco-select {
  background: rgba(255, 255, 255, 0.09);
  color: #ffffff;
  border: 1px solid rgba(255, 255, 255, 0.18);
  border-radius: 6px;
  padding: 0.26rem 0.5rem;
  font-size: 0.82rem;
}
.passi-eco-select option {
  color: #162335;
  background: #ffffff;
}
.passi-eco-auth {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  padding: 0.28rem 0.65rem;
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
  background: transparent;
  border: 1px solid rgba(255, 255, 255, 0.24);
  color: #ffffff;
  border-radius: 6px;
  padding: 0.25rem 0.5rem;
}
@media (max-width: 767.98px) {
  .passi-eco-nav {
    display: none;
    width: 100%;
    order: 3;
    padding-top: 0.35rem;
    flex-wrap: wrap;
  }
  .passi-eco-nav.open {
    display: flex;
  }
}
</style>
