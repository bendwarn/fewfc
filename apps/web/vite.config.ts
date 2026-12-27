import { defineConfig } from 'vite-plus'

export default defineConfig({
  run: {
    // 驗證會啟動本機服務，也需要繼承 CI 與各 worktree 的環境變數。
    cache: false,
    tasks: {
      verify: {
        dependsOn: ['typecheck', 'test:worktree'],
        command: [
          'vp run test:musea',
          'vp run test:component tests/component/Competition',
          // E2E 啟動時會建置正式 WASM，後續單元測試使用同一份產物。
          'vp run test:e2e',
          'FEWC_COMPETITION_TEST_WASM=./worker/wasm/fewfc.wasm vp run test:unit',
        ],
      },
    },
  },
})
