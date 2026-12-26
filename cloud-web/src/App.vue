<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import PassiHeader from './components/PassiHeader.vue'
import SmartHomeView from './views/SmartHomeView.vue'

const { t } = useI18n()
</script>

<template>
  <div class="smarthome-shell">
    <PassiHeader />
    <main class="smarthome-main">
      <SmartHomeView />
    </main>
    <footer class="smarthome-footer">
      <div class="container d-flex flex-wrap justify-content-between align-items-center gap-2">
        <span><i class="bi bi-fingerprint me-1" aria-hidden="true"></i>Passi · SmartHome</span>
        <span class="text-white-50">{{ t('footer.tagline') }}</span>
      </div>
    </footer>
  </div>
</template>

<style>
@import 'bootstrap/dist/css/bootstrap.min.css';
@import 'bootstrap-icons/font/bootstrap-icons.css';

body {
  margin: 0;
  font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif;
  background-color: #f8f9fa;
}
.smarthome-shell {
  min-height: 100vh;
  display: flex;
  flex-direction: column;
}
.smarthome-main {
  flex: 1;
}
.smarthome-footer {
  background: #181c22;
  color: rgba(255, 255, 255, 0.82);
  font-size: 0.85rem;
  padding: 1.1rem 0;
  margin-top: 3rem;
}
</style>
