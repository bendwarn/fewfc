# fewfc

[線上規則](https://www.cfecards.org/rule/latest/you-xi-gui-ze)隨版本更新。查舊局用 [5.16 原書](https://www.dropbox.com/scl/fi/4cigz3t61p07l5tkgvjyl/5.16.pdf?dl=0&rlkey=m2zx1x5dwb6cw7llyy8wt9xiy&st=mqligrpj)。圖騰法陣以 5.17 規則書第 38–39 頁為準。離山視同暫時失去能力、錦囊要求個人牌組與精靈，均為本站裁定。

## 測試版

房間與競賽預設 5.17，可改選「測試」。房主可在等候室切換。此版移除江湖，預設開啟[超級雙學派](GLOSSARY.md)。匯流世代可獨立開關，移除虛空職業及其專屬陣法，加入尋墨客與書仙。

上家上回合施展四張以上陣法才觸發點水扇附加效果。書仙可降至三張，5.16、5.17 須當回合發動流星步，測試版流星點水常駐。

## 本機

Rust 2024、Bun、pnpm、rustup。首次執行 `bun scripts/setup-worktree.ts`，再到 `apps/web` 執行 `bun run dev`。Cloud 的 Setup 和 Maintenance 使用 `bun scripts/setup-worktree.ts --cloud`。房間稽核用 sqlite3 唯讀開啟資料庫。Miniflare 的 V8 格式與 Bun 不相容，解碼需另裝 Node.js。

## Storybook

在 `apps/web` 執行 `bun run storybook` 可獨立預覽元件。使用 `pnpm exec nuxt dev` 時，則從同一個開發伺服器的 `/_storybook/` 進入。專案的 `bun run dev` 啟動 Wrangler，請另開 Storybook。

新增情境時從 `.storybook/preview` 匯入 `preview`，以 `preview.meta()` 和 `meta.story()` 撰寫。路由使用 `parameters.nuxt.route`，API 回應使用 `registerEndpoint`。執行 `bun run typecheck`、`bun run test:storybook` 和 `bun run test:storybook:layout` 驗證型別、互動及版面。

## Cloudflare

- 由 [GitHub Workflow](.github/workflows/ci-cd.yml) 負責部署。停用 Workers Builds 自動部署，避免同一次推送部署兩次。GitHub 的 production 環境另設審批。
- staging 和 production 各設 GitHub secrets `CLOUDFLARE_ACCOUNT_ID`、`CLOUDFLARE_API_TOKEN`。Token 範圍限部署帳號，Workers Scripts 讀寫、D1 編輯、Account Settings 讀取。自管網域路由另需 Workers Routes 寫入權。
- 各 Worker 分別設定至少 32 個隨機字元的 `BETTER_AUTH_SECRET`。Google／GitHub 登入另設對應的 `GOOGLE_CLIENT_ID`、`GOOGLE_CLIENT_SECRET` 或 `GITHUB_CLIENT_ID`、`GITHUB_CLIENT_SECRET`，各自註冊 `https://<origin>/api/auth/callback/google` 或 `/api/auth/callback/github`。相同電子郵件不足以授權綁定另一個身分。
- Dashboard 各環境獨立管理 `MAINTENANCE_MODE`。首次以 Wrangler `exports` 部署 Durable Object 後無法切回 migrations，確認命名空間對應後才部署。生命週期變更須用 `wrangler deploy`，不能漸進發布。

[本機議題](docs/local-issues/README.md)
