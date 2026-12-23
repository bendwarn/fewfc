# fewfc

[規則開發指南](docs/rules.md) · [本機議題](docs/local-issues/README.md)

## 本機

需 Rust 2024、rustup、Bun、pnpm。首次執行 `bun scripts/setup-worktree.ts`（Cloud Setup 和 Maintenance 加 `--cloud`），再到 `apps/web` 執行 `bun run dev`。

用 sqlite3 唯讀查房。Bun 不支援 Miniflare 的 V8 格式，解碼需 Node.js。

## Storybook

在 `apps/web` 用 `pnpm exec nuxt dev` 可開 `/_storybook/`。用 `bun run dev`（Wrangler）時另跑 `bun run storybook`。

從 `.storybook/preview` 匯入 `preview`，用 `preview.meta()` 和 `meta.story()` 寫情境。`parameters.nuxt.route` 設路由，`registerEndpoint` 模擬 API。

```sh
bun run typecheck
bun run test:storybook
bun run test:storybook:layout
```

## Cloudflare

- 由 [GitHub Workflow](.github/workflows/ci-cd.yml) 部署，停用 Workers Builds 自動部署。production 另設審批。
- staging 和 production 各設 GitHub secrets `CLOUDFLARE_ACCOUNT_ID`、`CLOUDFLARE_API_TOKEN`。Token 限部署帳號，Workers Scripts 讀寫、D1 編輯、Account Settings 讀取。自管路由另需 Workers Routes 寫入權。
- 各 Worker 獨立設定 `BETTER_AUTH_SECRET`（至少 32 個隨機字元）。Google／GitHub 登入分別設 `GOOGLE_CLIENT_ID`、`GOOGLE_CLIENT_SECRET` 或 `GITHUB_CLIENT_ID`、`GITHUB_CLIENT_SECRET`，註冊 `https://<origin>/api/auth/callback/google` 或 `/api/auth/callback/github`。不可僅憑相同信箱綁定身分。
- Dashboard 分環境管理 `MAINTENANCE_MODE`。首次用 Wrangler `exports` 部署 Durable Object 前確認命名空間，部署後無法切回 migrations。生命週期變更須用 `wrangler deploy`，不能漸進發布。
