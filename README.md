# fewfc

[規則開發指南](docs/rules.md) · [本機議題](docs/local-issues/README.md)

## 本機

需 Rust 2024、rustup、Node、Bun 1.5、pnpm。先跑 `bun scripts/setup-worktree.ts`（雲端加 `--cloud`），再到 `apps/web` 跑 `bun run dev`。

用 sqlite3 唯讀查房。Miniflare 的 V8 格式用 Node 解碼。

## Web 驗證與 Musea

在 `apps/web` 跑 `pnpm exec vp run verify` 重現 CI。型別檢查用 `vp run typecheck`（Vize、tsrs）。腳本已局部啟用 `bun -b`，勿套用到 Wrangler 或整個驗證流程。

`pnpm exec vp run musea` 開啟[畫廊](http://127.0.0.1:6006/__musea__/)。在 `stories/components/*.art.vue` 用 `<variant>` 寫情境、`definePlay` 驗收互動。用 `vp run test:musea` 跑情境與版面測試，`vp run build:musea` 建置畫廊。

## Cloudflare

- 由 [GitHub Workflow](.github/workflows/ci-cd.yml) 部署，停用 Workers Builds 自動部署。production 另設審批。
- staging 和 production 各設 GitHub secrets `CLOUDFLARE_ACCOUNT_ID`、`CLOUDFLARE_API_TOKEN`。Token 限部署帳號，Workers Scripts 讀寫、D1 編輯、Account Settings 讀取。自管路由另需 Workers Routes 寫入權。
- 各 Worker 獨立設定 `BETTER_AUTH_SECRET`（至少 32 個隨機字元）。Google／GitHub 登入分別設 `GOOGLE_CLIENT_ID`、`GOOGLE_CLIENT_SECRET` 或 `GITHUB_CLIENT_ID`、`GITHUB_CLIENT_SECRET`，註冊 `https://<origin>/api/auth/callback/google` 或 `/api/auth/callback/github`。不可僅憑相同信箱綁定身分。
- Dashboard 分環境管理 `MAINTENANCE_MODE`。首次用 Wrangler `exports` 部署 Durable Object 前確認命名空間，部署後無法切回 migrations。生命週期變更須用 `wrangler deploy`，不能漸進發布。
