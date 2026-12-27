<script setup lang="ts">
import { useColorTheme } from '../mocks/useColorTheme'

useColorTheme().setPreference('dark')
</script>

<template>
  <slot />
</template>
