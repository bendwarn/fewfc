# 79 Adapt the Computer Player’s paired search budget

## Triage

ready-for-agent

## Goal

在候選難分高下、配對樣本互相推翻，或候選可能改變模擬中的敗亡結果時，讓電腦玩家多比較幾份未知手牌。668 個有完整配對的驗證局面中，有 190 個出現至少一個候選相對於基準招在兩份樣本中一勝一負。

## Acceptance Criteria

- [x] 每個根分支先共用兩份樣本。局面明朗時在初始樣本後停止，符合加搜條件時，用新種子和同一份樣本比較基準招與最有競爭力的候選。
- [x] 每次選招最多檢查六份未知手牌和二十次根分支模擬。補充比較中斷時沿用已完成的配對。
- [x] 相同的合法可見資訊與手牌記憶得到可重現的決策。盾上同陣法、單張牌的比較沿用既有保牌條件。
- [x] 提供固定樣本的對照政策。在相同局面檢查加搜次數、命令合法性與時間，區分重播覆蓋與對局結果。

## Implementation and Verification

自適應搜尋以分差、配對結果的分歧及模擬敗亡情況估計加搜需求。補充樣本給基準招和最多兩個入圍候選，只有完整配對才進入比較。本議題的對照以固定樣本的 `Lookahead` 為基準。後續採用的 15% 戰術評分版本沿用自適應搜尋。 [最終對戰與採用結果](081-calibrate-computer-player-fuzzy-weights.md#最終對戰與採用)

- 847 個 Rust 測試通過，含加搜條件、完整配對、盾上保牌及暗牌重排後決策可重現的檢查。
- 比較同一組 682 個合法決策，兩種政策各保有 44 項的採用與略過案例。有 75 個局面的第一個命令不同。
- 固定搜尋平均 7.40 次根分支模擬，最多 9 次。自適應搜尋平均 10.35 次，最多 20 次。同批雲端並行重播的選招 p95 約為 0.98 秒與 1.58 秒。
- 5.17 的單挑對照用兩個種子各交換先後手一次，自適應搜尋取得 3 勝 1 敗，四局皆通過重播驗證。樣本數仍小，採用成本與更多對局的結果留待 [#81](081-calibrate-computer-player-fuzzy-weights.md) 校準。

雲端重播資料存於 `/workspace/scratch/computer-audit/review/adaptive/`。

## References

[現行搜尋](../../src/application/computer_player/tree.rs) · [採用及略過驗證](081-calibrate-computer-player-fuzzy-weights.md#採用及略過) · [仙台地鐵預測模糊控制](https://www.jstage.jst.go.jp/article/sicetr1965/19/11/19_11_873/_article/-char/en)
