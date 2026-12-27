# 本機議題

一般議題 #1–81 已結案，#082 待辦，下一號為 083。競賽獨立編號，01–28 已結案，下一號為 29。

01–22 僅驗收首場辦賽範圍。24–28 在 `apps/web` 跑 `bun run test:review-matrix`。重啟證據限本機 workerd 與持久 SQLite，正式平台事故恢復維持 HOLD。

[Bracket](https://github.com/evroon/bracket) 的 AGPLv3 涉及網路服務義務，引用概念與移植原始碼的授權風險不同。

## TODO

- [ ] #082 驗證 Bun 執行 Wrangler。Bun 1.5.0 搭配 Wrangler 4.176.0 時，`bun -b run dev` 會啟動，但 `/login` 回傳 503。追蹤 [Bun 的 undici dispatcher 修復](https://github.com/oven-sh/bun/pull/50858) 與 [Wrangler 的相容性檢查](https://github.com/cloudflare/workers-sdk/issues/15717)。兩端支援後，在 macOS 與 Linux CI 確認登入頁回傳 200、D1 遷移、房間 WebSocket 與 E2E 通過，再比較效能。驗收前維持 Node 執行 Wrangler。
