<template>
  <label v-if="vacancies > 0" class="computer-seat-fill">
    <input v-model="fill" type="checkbox" :disabled="disabled">
    <span>
      <strong>由電腦補位</strong>
      <small>開局時補上 {{ vacancies }} 席</small>
    </span>
  </label>
</template>

<script setup lang="ts">
defineProps<{ vacancies: number; disabled?: boolean }>()
const fill = defineModel<boolean>({ required: true })
</script>

<style scoped>
.computer-seat-fill {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 44px;
  padding: 10px 12px;
  border: 1px solid var(--ui-glass-stroke);
  border-radius: 12px;
  color: var(--app-text);
}
.computer-seat-fill input {
  width: 16px;
  height: 16px;
  accent-color: var(--app-accent);
}
.computer-seat-fill span { display: grid; gap: 2px; font-size: 13px; }
.computer-seat-fill small { color: var(--app-text-muted); font-size: 11px; }
</style>
