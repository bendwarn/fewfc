# fewfc

[線上規則](https://www.cfecards.org/rule/latest/you-xi-gui-ze)隨版本更新。查舊局用 [5.16 原書](https://www.dropbox.com/scl/fi/4cigz3t61p07l5tkgvjyl/5.16.pdf?dl=0&rlkey=m2zx1x5dwb6cw7llyy8wt9xiy&st=mqligrpj)。圖騰法陣以 5.17 規則書第 38–39 頁為準。離山視同暫時失去能力、錦囊要求個人牌組與精靈，均為本站裁定。

## 測試版

建立房間或競賽時，將規則版本從預設的 5.17 切換到「測試」。房主也能在等候室切換版本。測試版沿用 5.17，移除江湖，加入預設開啟的「超級雙學派」。戰法師、戰道者、影道者、幻行者、法幻士各有兩條轉職路徑，繼承兩個學派的能力。

「匯流世代」可獨立開關。測試版匯流移除虛空職業及其專屬陣法，加入尋墨客與書仙。

## 點水扇的張數判定

5.16、5.17 和「測試」都按[陣法原定張數](GLOSSARY.md)判定。聖術用三張牌施展氣壁仍算四張，生陣專精用兩張牌施展生陣仍算三張。刃影瞬殺與 5.16 的五種天劫攻擊沒有固定張數，無法觸發點水扇。

一般門檻為四張。5.16、5.17 的書仙須在當回合發動流星步才降為三張，「測試」的書仙則由流星點水常駐降低門檻。已記錄的對局仍按原事件重播。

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
