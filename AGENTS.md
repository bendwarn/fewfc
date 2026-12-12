# fewfc

- 改規則先辨 5.16／5.17。修錯只影響後續命令，重播用原事件。Web enum 欄位用 `rename_all_fields`，`rename_all` 只改 variant。跑 `cargo test --locked`。
- 玩家文案用繁中與官方原名，未知 ID 給中文備援。註解用中文。畫面驗收看 Storybook（`story-only-visuals`）。點擊前啟動 `waitForGameCommand`，收到結果再重載。`roomState` 廣播不代表命令已提交。
- 查本機房間用 `bun scripts/inspect-room-record.ts --help`。事件順序不代表分次結算，別揭露旁人的暗牌。
- [環境、部署與規則來源](README.md) · [本機議題與競賽驗收](docs/local-issues/README.md)
