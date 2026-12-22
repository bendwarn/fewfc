<template>
  <main v-if="!routeReady" class="route-state" aria-live="polite">
    <div class="route-state-content"><span class="route-spinner" aria-hidden="true" /><h1>正在載入</h1><p>正在恢復房間狀態。</p></div>
  </main>
  <main v-else-if="roomRouteError" class="route-state">
    <div class="route-state-content"><h1>{{ roomRouteError }}</h1><button class="primary-button" type="button" @click="returnToLobby">返回大廳</button></div>
  </main>
  <main v-else class="game-page" :data-in-game="!roomWaiting">
    <div class="sr-only" role="status" aria-atomic="true">{{ waitingAnnouncement }}</div>
    <p v-if="invalidCompetitionMode" class="form-error" role="alert">
      競賽房間資訊無法確認，已停用房間管理操作。
      <button class="ghost-button" type="button" :disabled="game.isLoading.value" @click="game.refreshOnlineGame()">
        重新查詢房間
      </button>
    </p>
    <CompetitionClockDisplay
      :read-clock="game.readCompetitionClock"
      @interaction-locked="competitionInteractionLocked = $event"
      v-if="competitionRoomMode.kind === 'competition'"
      :mode="competitionRoomMode"
      :game-id="typeof route.params.gameId === 'string' ? route.params.gameId : ''"
      :room-game-id="onlineMetadata?.gameId ?? null"
      :session-user-id="session.userId.value || null"
      :member-user-id="currentMember?.userId ?? null"
    />
    <RoomOperationClock
      v-if="game.operationClock.value"
      :clock="game.operationClock.value"
      :player-label="playerLabel"
    />
    <template v-if="!roomWaiting">
      <div v-if="state.status === 'Preparing' && !game.interaction.value.canChooseInitialPouch" class="room-waiting-status" role="status">
        <strong>等待選擇錦囊</strong>
        <span v-if="state.initialPouchSelection">
          等待 {{ state.initialPouchSelection.remainingPlayers.map(playerLabel).join('、') }} 完成選擇。
          已完成：{{ state.turnOrder.filter(player => !state.initialPouchSelection!.remainingPlayers.includes(player)).map(playerLabel).join('、') || '尚無' }}
        </span>
        <span v-else>所有玩家已完成選擇，伺服器正在洗牌與發牌。</span>
      </div>
      <div
        v-if="state.pendingChoice && !pouchChoiceKind
          && (state.pendingChoice.visibility === 'hidden' || viewer !== state.pendingChoice.player)"
        class="room-waiting-status"
        role="status"
      >
        <strong>等待 {{ playerLabel(state.pendingChoice.player) }}</strong>
        <span>{{ pendingChoiceLabel(state.pendingChoice) }}</span>
      </div>
      <div v-if="state.pendingRandomness" class="room-waiting-status" role="status">
        <strong>伺服器正在洗牌</strong>
        <span>
          正在安全地{{ state.pendingRandomness.operation === 'discardShuffle' ? '洗棄牌並放回牌組' : '洗牌組' }}
          {{ state.pendingRandomness.cardCount }} 張牌。
        </span>
      </div>
    </template>
    <div
      class="battle-layout"
      :class="{ 'battle-scene': !roomWaiting }"
      :style="roomWaiting ? undefined : battleLayoutStyle"
    >
        <div class="battlefield-nav" role="navigation" aria-label="戰局導覽">
          <NuxtLink
            v-if="competitionReturnPath"
            class="back-button battlefield-back"
            :to="competitionReturnPath"
            aria-label="返回賽事"
            title="返回賽事"
          >←</NuxtLink>
          <button
            v-else-if="ordinaryRoomMode"
            class="back-button battlefield-back"
            type="button"
            aria-label="返回大廳"
            title="返回大廳"
            @click="returnToLobby"
          >←</button>
          <button
            v-if="ordinaryRoomMode && !roomWaiting && !currentMember"
            class="ghost-button observer-leave"
            type="button"
            :disabled="game.isLoading.value"
            @click="leaveWaitingRoom"
          >離開觀戰</button>
        </div>
      <template v-if="!roomWaiting">
        <BattlefieldBoard
          ref="battlefield"
          :state="state"
          :display-names="displayNames"
          :latest-event="latestVisibleEvent"
          :anchor-player="ownPlayer || null"
          mode="live"
          :selected-card-ids="game.selectedCards.value"
          :selectable-player="game.canSelectCard(ownPlayer) ? ownPlayer : null"
          :cards-disabled="!roomConnected"
          :connected-players="connectedPlayers"
          :computer-players="onlineMetadata?.computerPlayers"
          :computer-player-names="onlineMetadata?.computerPlayerNames"
          :reconnecting-player="game.connectionState.value === 'reconnecting' ? ownPlayer : null"
          :show-turn-controls="!gameFinished && viewer === state.currentPlayer"
          @select-card="game.toggleCardSelection"
          @respond-to-choice="openPendingChoiceFromDetails"
          @detail-state-change="detailsOpen = $event"
        >
          <template #terminal-resolution>
            <GameConclusionPanel
              v-if="gameFinished"
              :state="state"
              :team-label="teamLabel"
              :player-label="playerLabel"
              animate
            >
              <template #actions>
                <NuxtLink v-if="competitionReturnPath" class="primary-button" :to="competitionReturnPath">
                  返回賽事 <span>→</span>
                </NuxtLink>
                <button v-else-if="ordinaryRoomMode && currentMember" class="primary-button" type="button" :disabled="game.isLoading.value" @click="restartGame">
                  返回房間 <span>→</span>
                </button>
                <button v-else-if="ordinaryRoomMode" class="primary-button" type="button" :disabled="game.isLoading.value" @click="leaveWaitingRoom">
                  離開觀戰
                </button>
              </template>
            </GameConclusionPanel>
          </template>
          <template #turn-controls>
              <div
                v-if="!gameFinished && viewer === state.currentPlayer"
                class="turn-controls battle-turn-controls"
              >
                <p v-if="game.isLoading.value" class="action-processing">處理中</p>
                <p v-else-if="game.errorMessage.value" class="action-error" role="alert">
                  {{ game.errorMessage.value }}
                </p>

                <section class="ability-panel battle-action-group battle-glass" aria-labelledby="ability-panel-title">
                  <div class="battle-action-label">
                    <h3 id="ability-panel-title">能力</h3>
                    <small>使用後仍可行動</small>
                  </div>
                  <div class="action-candidates battle-action-options">
                    <button
                      v-for="(pouchAction, abilityIndex) in pouchStrategyActions"
                      :key="`pouch-${pouchAction.label}`"
                      type="button"
                      v-bind="actionHint(pouchAction.detail)"
                      :aria-keyshortcuts="shortcutLabel(ABILITY_SHORTCUT_KEYS, abilityIndex)"
                      data-keyboard-shortcut="ability"
                      :disabled="!roomConnected || game.isLoading.value"
                      @click="startPouchAction(pouchAction)"
                    >
                      {{ pouchAction.label }}
                    </button>
                    <button
                      v-for="(ability, abilityIndex) in directPlayableAbilities"
                      :key="playableAbilityKey(ability)"
                      type="button"
                      v-bind="actionHint(playableActionDetail(ability))"
                      :aria-label="playableActionIdentity(ability)"
                      :aria-keyshortcuts="shortcutLabel(
                        ABILITY_SHORTCUT_KEYS,
                        directAbilityShortcutOffset + abilityIndex,
                      )"
                      data-keyboard-shortcut="ability"
                      @click="startDirectAbility(ability)"
                    >
                      {{ ability.name }}
                    </button>
                    <div
                      v-if="darkSpiritPicker"
                      class="spirit-level-picker"
                      role="group"
                      aria-label="暗靈：選擇指定等級"
                      @click.stop
                    >
                      <button
                        ref="darkSpiritMenuTrigger"
                        class="spirit-level-trigger"
                        type="button"
                        v-bind="actionHint(playableActionDetail(darkSpiritPicker.representative))"
                        :aria-keyshortcuts="shortcutLabel(
                          ABILITY_SHORTCUT_KEYS,
                          darkSpiritShortcutIndex,
                        )"
                        data-keyboard-shortcut="ability"
                        aria-haspopup="menu"
                        :aria-expanded="darkSpiritMenuOpen"
                        aria-controls="dark-spirit-level-menu"
                        @click="toggleDarkSpiritMenu"
                      >
                        暗靈
                      </button>
                      <AnchoredSurface
                        id="dark-spirit-level-menu"
                        :open="darkSpiritMenuOpen"
                        :anchor="darkSpiritMenuTrigger"
                        role="menu"
                        placement="top-start"
                        :return-focus="false"
                        surface-class="spirit-level-options"
                        @keydown="event => handleSpiritMenuKeydown(event, 'dark')"
                        @close="closeDarkSpiritMenu"
                      >
                        <button
                          v-for="ability in darkSpiritPicker.options"
                          :key="playableAbilityKey(ability)"
                          type="button"
                          role="menuitem"
                          v-bind="actionHint(playableActionDetail(ability))"
                          :aria-label="`暗靈：指定為 ${ability.declaredLevel} 級`"
                          @click="startDarkSpiritAction(ability)"
                        >
                          {{ ability.declaredLevel }} 級
                        </button>
                      </AnchoredSurface>
                    </div>
                    <div
                      v-if="splendorPicker"
                      class="spirit-level-picker"
                      role="group"
                      aria-label="絢爛：選擇指定等級"
                      @click.stop
                    >
                      <button
                        ref="splendorMenuTrigger"
                        class="spirit-level-trigger splendor-level-trigger"
                        type="button"
                        v-bind="actionHint(playableActionDetail(splendorPicker.representative))"
                        :aria-keyshortcuts="shortcutLabel(
                          ABILITY_SHORTCUT_KEYS,
                          splendorShortcutIndex,
                        )"
                        data-keyboard-shortcut="ability"
                        aria-haspopup="menu"
                        :aria-expanded="splendorMenuOpen"
                        aria-controls="splendor-level-menu"
                        @click="toggleSplendorMenu"
                      >
                        絢爛
                      </button>
                      <AnchoredSurface
                        id="splendor-level-menu"
                        :open="splendorMenuOpen"
                        :anchor="splendorMenuTrigger"
                        role="menu"
                        placement="top-start"
                        :return-focus="false"
                        surface-class="spirit-level-options splendor-level-options"
                        @keydown="event => handleSpiritMenuKeydown(event, 'splendor')"
                        @close="closeSplendorMenu"
                      >
                        <button
                          v-for="ability in splendorPicker.options"
                          :key="playableAbilityKey(ability)"
                          type="button"
                          role="menuitem"
                          v-bind="actionHint(playableActionDetail(ability))"
                          :aria-label="`絢爛：指定為 ${ability.declaredLevel} 級`"
                          @click="startSplendorAction(ability)"
                        >
                          {{ ability.declaredLevel }} 級
                        </button>
                      </AnchoredSurface>
                    </div>
                    <button
                      v-if="game.playableDiscardRetrieval.value"
                      class="retrieve-action"
                      type="button"
                      v-bind="actionHint(discardRetrievalDetail)"
                      :aria-keyshortcuts="shortcutLabel(
                        ABILITY_SHORTCUT_KEYS,
                        discardRetrievalShortcutIndex,
                      )"
                      data-keyboard-shortcut="ability"
                      :disabled="!roomConnected"
                      @click="submitPlayableAction(game.playableDiscardRetrieval.value)"
                    >
                      棄牌回收
                    </button>
                    <p v-if="!pouchStrategyActions.length && !game.playableAbilities.value.length && !game.playableDiscardRetrieval.value">
                      目前沒有可用能力
                    </p>
                  </div>
                </section>

                <section class="action-panel battle-action-group battle-action-group--primary battle-glass" aria-labelledby="action-panel-title">
                  <div class="battle-action-label">
                    <h3 id="action-panel-title">行動</h3>
                    <span v-if="game.selectedCards.value.length" class="selection-count">已選 {{ game.selectedCards.value.length }} 張</span>
                    <small>本回合擇一</small>
                  </div>
                  <div v-if="!game.isLoading.value" class="action-candidates battle-action-options">
                    <button
                      v-for="(action, actionIndex) in game.playableMainActions.value"
                      :key="`${action.type}:${action.id}:${action.cards.join('-')}:${action.type === 'performFormation' ? `${action.starSubstitution?.card ?? 'printed'}:${action.matchOption?.role ?? 'default'}:${action.matchOption?.card ?? ''}` : 'profession'}`"
                      type="button"
                      v-bind="actionHint(playableActionDetail(action))"
                      :aria-label="playableActionIdentity(action)"
                      :aria-keyshortcuts="shortcutLabel(ACTION_SHORTCUT_KEYS, actionIndex)"
                      data-keyboard-shortcut="action"
                      @click="startPlayableAction(action)"
                    >
                      {{ playableActionName(action) }}
                    </button>
                    <button
                      v-if="showSkip"
                      class="skip-action"
                      type="button"
                      :disabled="!roomConnected"
                      :aria-keyshortcuts="shortcutLabel(
                        ACTION_SHORTCUT_KEYS,
                        game.playableMainActions.value.length,
                      )"
                      data-keyboard-shortcut="action"
                      @click="game.playablePass.value && submitPlayableAction(game.playablePass.value)"
                    >
                      跳過
                    </button>
                  </div>
                  <p
                    v-if="!game.isLoading.value && !game.playableMainActions.value.length && !game.errorMessage.value"
                    class="action-prompt"
                  >
                    {{ game.selectedCards.value.length ? '所選手牌沒有可用行動，請調整選牌' : '選擇手牌以尋找可用行動' }}
                  </p>
                </section>

                <AnchoredSurface
                  v-if="actionDetail"
                  open
                  :anchor="actionDetail.anchor"
                  role="tooltip"
                  placement="top-start"
                  :return-focus="false"
                  surface-class="action-detail battle-action-note"
                  @close="hideActionDetail"
                >
                  {{ actionDetail.text }}
                </AnchoredSurface>
              </div>
          </template>
          <template #overlay="{ battleContext }">

          <RoomChoiceDialog
            v-if="virtualFormationCardDraft"
            :battle-context="battleContext"
            :clock="game.operationClock.value"
            :player-label="playerLabel"
            labelledby="virtual-formation-card-title"
            initial-focus-selector=".virtual-formation-card-option"
            @close="closeVirtualFormationCardDraft"
          >
            <div ref="virtualFormationCardDialog" class="virtual-formation-card-dialog">
              <h2 id="virtual-formation-card-title">
                {{ virtualFormationCardDraft.name }}：選擇虛擬牌
              </h2>
              <table class="virtual-formation-card-matrix">
                <caption class="sr-only">列為五行，欄為等級；選擇後立即發動能力。</caption>
                <thead>
                  <tr>
                    <th scope="col"><span class="sr-only">五行</span></th>
                    <th
                      v-for="level in virtualFormationCardDraft.inputRequirement.levels"
                      :key="`virtual-level-${level}`"
                      scope="col"
                    >
                      {{ level }} 級
                    </th>
                  </tr>
                </thead>
                <tbody>
                  <tr
                    v-for="element in virtualFormationCardDraft.inputRequirement.elements"
                    :key="`virtual-element-${element}`"
                  >
                    <th scope="row">{{ environmentLabel(element) }}</th>
                    <td
                      v-for="level in virtualFormationCardDraft.inputRequirement.levels"
                      :key="`${element}-${level}`"
                    >
                      <button
                        class="virtual-formation-card-option"
                        type="button"
                        :disabled="game.isLoading.value || !roomConnected"
                        :aria-label="`${virtualFormationCardDraft.name}：${environmentLabel(element)} ${level} 級`"
                        @click="chooseVirtualFormationCard(element, level)"
                      >
                        {{ level }}
                      </button>
                    </td>
                  </tr>
                </tbody>
              </table>
              <button
                class="virtual-formation-card-cancel"
                type="button"
                :disabled="game.isLoading.value"
                @click="closeVirtualFormationCardDraft()"
              >
                取消
              </button>
            </div>
          </RoomChoiceDialog>

          <RoomChoiceDialog
            v-if="state.status === 'Preparing' && game.interaction.value.canChooseInitialPouch"
            :battle-context="battleContext"
            :clock="game.operationClock.value"
            :player-label="playerLabel"
            aria-label="選擇初始錦囊"
            :close-disabled="true"
          >
            <div>
              <h2>選擇初始錦囊</h2>
              <p>先從個人牌組選一張牌；所有玩家完成後才洗牌發牌。</p>
              <CardChoiceMatrix
                :cards="ownDeckCards"
                :disabled="game.isLoading.value || !roomConnected"
                label="初始錦囊牌組矩陣"
                caption="依五行與等級選擇初始錦囊"
                action-label="選擇作為初始錦囊"
                @choose="chooseInitialPouchCard"
              />
            </div>
          </RoomChoiceDialog>

          <RoomChoiceDialog
            v-if="secretStrategyDraft"
            :battle-context="battleContext"
            :clock="game.operationClock.value"
            :player-label="playerLabel"
            :aria-label="`秘計‧${strategyLabel(secretStrategyOptionStrategy(secretStrategyDraft))}：選擇輸入`"
            @close="resetSecretStrategyDraft"
          >
            <div>
              <h2>秘計‧{{ strategyLabel(secretStrategyOptionStrategy(secretStrategyDraft)) }}</h2>
              <p class="action-detail battle-action-note">{{ presentSecretStrategyOption(secretStrategyDraft) }}</p>

              <div
                v-if="secretStrategyDraft.type === 'targetPlayer'"
                class="choice-options"
                aria-label="離山目標"
              >
                <button
                  v-for="player in secretStrategyDraft.targetPlayers"
                  :key="`secret-strategy-target-${player}`"
                  type="button"
                  :class="{ selected: secretStrategyTargetSelection === player }"
                  :aria-pressed="secretStrategyTargetSelection === player"
                  :disabled="game.isLoading.value || !roomConnected"
                  @click="secretStrategyTargetSelection = player"
                >
                  {{ playerLabel(player) }}
                </button>
              </div>

              <template v-if="secretStrategyDraft.type === 'star'">
                <h3>瞞天：取得星辰效果或破除星辰</h3>
                <div class="choice-options" aria-label="瞞天選擇">
                  <button
                    v-for="star in secretStrategyDraft.gainStars"
                    :key="`secret-strategy-star-${star}`"
                    type="button"
                    :class="{ selected: secretStrategyStarSelection === star && !secretStrategyBreakStar }"
                    :aria-pressed="secretStrategyStarSelection === star && !secretStrategyBreakStar"
                    :disabled="game.isLoading.value || !roomConnected"
                    @click="secretStrategyStarSelection = star; secretStrategyBreakStar = false"
                  >
                    取得 {{ starLabel(star) }}
                  </button>
                  <button
                    v-for="star in secretStrategyDraft.breakStars"
                    :key="`secret-strategy-break-star-${star}`"
                    type="button"
                    :class="{ selected: secretStrategyStarSelection === star && secretStrategyBreakStar }"
                    :aria-pressed="secretStrategyStarSelection === star && secretStrategyBreakStar"
                    :disabled="game.isLoading.value || !roomConnected"
                    @click="secretStrategyStarSelection = star; secretStrategyBreakStar = true"
                  >
                    破除 {{ starLabel(star) }}
                  </button>
                </div>
              </template>

              <template v-if="secretStrategyDraft.type === 'environment'">
                <h3>走為：破除環境或捨棄手牌</h3>
                <div class="choice-options" aria-label="走為選擇">
                  <button
                    type="button"
                    :class="{ selected: secretStrategyRetreatSelection === 'clearEnvironment' }"
                    :aria-pressed="secretStrategyRetreatSelection === 'clearEnvironment'"
                    :disabled="game.isLoading.value || !roomConnected"
                    @click="secretStrategyRetreatSelection = 'clearEnvironment'"
                  >
                    破除環境
                  </button>
                  <button
                    v-for="card in ownHandCards"
                    :key="`secret-strategy-hand-${card.id}`"
                    type="button"
                    :class="{ selected: secretStrategyRetreatSelection === card.id }"
                    :aria-pressed="secretStrategyRetreatSelection === card.id"
                    :disabled="game.isLoading.value || !roomConnected"
                    @click="secretStrategyRetreatSelection = card.id"
                  >
                    捨棄 {{ card.label }}
                  </button>
                </div>
              </template>

              <div class="choice-options choice-actions">
                <button
                  class="choice-confirm"
                  type="button"
                  :disabled="!canSubmitSecretStrategyDraft || game.isLoading.value || !roomConnected"
                  @click="submitSecretStrategyDraft"
                >
                  確認
                </button>
                <button type="button" :disabled="game.isLoading.value" @click="resetSecretStrategyDraft">
                  取消
                </button>
              </div>
            </div>
          </RoomChoiceDialog>

          <RoomChoiceDialog
            v-if="pouchChoiceKind && !detailsOpen"
            :key="state.pendingChoice?.visibility === 'visible' ? state.pendingChoice.choiceId : pouchChoiceKind"
            :battle-context="battleContext"
            :clock="game.operationClock.value"
            :player-label="playerLabel"
            :aria-label="pouchChoiceKind === 'chain' ? '連環：選擇錦囊' : '牽羊：交換牌'"
            :close-disabled="Boolean(state.pendingChoice)"
            @close="resetPouchChoice"
          >
            <div>
              <h2>{{ pouchChoiceKind === 'chain' ? '連環：選擇牌組牌' : '牽羊：交換牌' }}</h2>
              <p v-if="pouchChoiceKind === 'chain'">
                先選擇給予對象，再依五行與等級選一張作為錦囊；也可再選一張公開觸發秘計。
              </p>
              <p v-else>各選 {{ pouchSwapRequiredCount }} 張牌組牌與棄牌交換，之後洗牌。</p>

              <template v-if="pouchChoiceKind === 'chain'">
                <ChainChoice
                  :pouch-owners="chainPouchOwners"
                  :pouch-owner="effectiveChainPouchOwner"
                  :pouch-cards="chainPouchCards"
                  :pouch-card="chainPouchCard"
                  :trigger-cards="chainTriggerCards"
                  :trigger-card="chainTriggerCard"
                  :strategy-options="chainStrategyOptions"
                  :selected-strategy="chainStrategySelection"
                  :selected-strategy-action="selectedChainStrategyAction"
                  :selected-target="strategyTargetSelection"
                  :selected-star="strategyStarSelection"
                  :break-star="strategyBreakStar"
                  :selected-retreat-card="strategyDiscardCard"
                  :hand-cards="ownHandCards"
                  :player-label="playerLabel"
                  :strategy-label="strategyLabel"
                  :star-label="starLabel"
                  @select-pouch-owner="pouchOwnerSelection = $event"
                  @choose-pouch-card="chooseChainPouchCard"
                  @clear-pouch-card="clearChainPouchCard"
                  @choose-trigger-card="chooseChainTriggerCard"
                  @clear-trigger-card="clearChainTriggerCard"
                  @select-strategy="chainStrategySelection = $event"
                  @select-target="strategyTargetSelection = $event"
                  @select-star="selectChainStar"
                  @select-retreat-card="strategyDiscardCard = $event"
                />
              </template>

              <template v-else>
                <CardChoiceMatrix
                  :cards="pouchSwapSelectableDeckCards"
                  :selected-cards="pouchDeckSelection"
                  :maximum="pouchSwapRequiredCount"
                  mode="toggle"
                  label="牽羊牌組矩陣"
                  caption="依五行與等級選擇牽羊交換的牌組牌"
                  action-label="選擇牽羊牌組牌"
                  @choose="togglePouchCard('pouchDeck', $event, pouchSwapRequiredCount)"
                />
                <h3>選擇 {{ pouchSwapRequiredCount }} 張要放回牌組的牌</h3>
                <CardChoiceMatrix
                  :cards="pouchSwapReturnCards"
                  :selected-cards="pouchDiscardSelection"
                  :maximum="pouchSwapRequiredCount"
                  mode="toggle"
                  label="牽羊回收矩陣"
                  caption="依五行與等級選擇牽羊放回牌組的牌"
                  action-label="選擇牽羊回收牌"
                  @choose="togglePouchCard('pouchDiscard', $event, pouchSwapRequiredCount)"
                />
              </template>

              <div class="choice-options choice-actions">
                <button
                  class="choice-confirm"
                  type="button"
                  :disabled="!canSubmitPouchChoice || game.isLoading.value || !roomConnected"
                  @click="submitPouchChoice"
                >
                  確認
                </button>
                <button v-if="!state.pendingChoice" type="button" @click="resetPouchChoice">取消</button>
              </div>
            </div>
          </RoomChoiceDialog>

          <RoomChoiceDialog
            v-if="state.pendingChoice?.visibility === 'visible'
              && !pouchChoiceKind
              && viewer === state.pendingChoice.player
              && !detailsOpen"
            :key="state.pendingChoice.choiceId"
            :battle-context="battleContext"
            :clock="game.operationClock.value"
            :player-label="playerLabel"
            :aria-label="pendingChoiceLabel(state.pendingChoice)"
            :close-disabled="true"
          >
            <div>
              <h2>{{ pendingChoiceLabel(state.pendingChoice) }}</h2>
              <template v-if="state.pendingChoice.choice.type === 'card'">
                <CardChoiceMatrix
                  v-if="state.pendingChoice.reason.type === 'echoRingingMetalDeckCard'"
                  :cards="state.pendingChoice.choice.cards"
                  :selected-cards="game.selectedChoiceCards.value"
                  :maximum="state.pendingChoice.choice.maximum"
                  :disabled="game.isLoading.value || !roomConnected"
                  mode="toggle"
                  label="商調‧鳴金牌組矩陣"
                  caption="依五行與等級選擇商調‧鳴金檢索的牌組牌"
                  action-label="選擇商調‧鳴金牌組牌"
                  @choose="game.choosePendingCard"
                />
                <div v-else class="choice-cards">
                  <GameCard
                    v-for="card in state.pendingChoice.choice.cards"
                    :key="card.id"
                    class="choice-card"
                    :card="card"
                    selectable
                    :selected="!isImmediateCardChoice(state.pendingChoice.choice)
                      && game.selectedChoiceCards.value.includes(card.id)"
                    :interpretations="state.cardInterpretations"
                    :disabled="game.isLoading.value || !roomConnected
                      || (!isImmediateCardChoice(state.pendingChoice.choice)
                        && game.selectedChoiceCards.value.length >= state.pendingChoice.choice.maximum
                        && !game.selectedChoiceCards.value.includes(card.id))"
                    @select="game.choosePendingCard(card.id)"
                  />
                </div>
                <p
                  v-if="!isImmediateCardChoice(state.pendingChoice.choice)"
                  class="choice-count"
                >
                  {{ cardChoiceDraftCount(
                    state.pendingChoice.choice,
                    game.selectedChoiceCards.value.length,
                  ) }}
                </p>
                <button
                  v-if="!isImmediateCardChoice(state.pendingChoice.choice)"
                  class="choice-submit"
                  type="button"
                  :disabled="game.isLoading.value || !roomConnected || !game.canSubmitPendingChoice.value"
                  @click="game.submitPendingChoice()"
                >
                  確認選擇
                </button>
                <button
                  v-if="state.pendingChoice.reason.type === 'clearWind'"
                  class="choice-submit"
                  type="button"
                  :disabled="game.isLoading.value || !roomConnected"
                  @click="game.discardClearWindCard()"
                >
                  捨棄此牌
                </button>
              </template>
              <div
                v-if="state.pendingChoice.choice.type === 'player'"
                class="choice-options"
                aria-label="選擇玩家"
              >
                <button
                  v-for="player in state.pendingChoice.choice.players"
                  :key="`choice-player-${player}`"
                  type="button"
                  :disabled="game.isLoading.value || !roomConnected"
                  :aria-label="`選擇玩家 ${playerLabel(player)}`"
                  @click="game.choosePendingPlayer(player)"
                >
                  {{ playerLabel(player) }}
                </button>
              </div>
              <SplitEarthFormationChoice
                v-if="state.pendingChoice.choice.type === 'formation'
                  && usesSplitEarthFormationGroups(state.pendingChoice.choice)"
                :key="splitEarthChoiceKey(state.pendingChoice.choice, state.turnNumber, roomConnected)"
                :groups="state.pendingChoice.choice.formationGroups"
                :disabled="game.isLoading.value || !roomConnected"
                @select="game.choosePendingFormation"
              />
              <div
                v-else-if="state.pendingChoice.choice.type === 'formation'
                  && state.pendingChoice.choice.formations.length > 0"
                class="choice-options"
                aria-label="選擇陣法"
              >
                <button
                  v-for="formationId in state.pendingChoice.choice.formations"
                  :key="`choice-formation-${formationId}`"
                  type="button"
                  :disabled="game.isLoading.value || !roomConnected"
                  :aria-label="`選擇陣法 ${formationChoiceLabel(formationId)}`"
                  @click="game.choosePendingFormation(formationId)"
                >
                  {{ formationChoiceLabel(formationId) }}
                </button>
              </div>
              <div
                v-if="state.pendingChoice.choice.type === 'environment'"
                class="choice-options"
                :aria-label="state.pendingChoice.reason.type === 'southSpiritArrayElement' ? '選擇攻擊屬性' : '選擇環境'"
              >
                <button
                  v-for="environment in state.pendingChoice.choice.environments"
                  :key="`choice-environment-${environment}`"
                  type="button"
                  :disabled="game.isLoading.value || !roomConnected"
                  :aria-label="`${state.pendingChoice.reason.type === 'southSpiritArrayElement' ? '選擇攻擊屬性' : '選擇環境'} ${environmentLabel(environment)}`"
                  @click="game.choosePendingEnvironment(environment)"
                >
                  {{ environmentLabel(environment) }}
                </button>
              </div>
              <button
                v-if="'canDecline' in state.pendingChoice.choice && state.pendingChoice.choice.canDecline"
                class="choice-submit"
                type="button"
                :disabled="game.isLoading.value || !roomConnected"
                @click="game.declinePendingChoice()"
              >
                {{ state.pendingChoice.reason.type === 'echoCost' ? '放棄迴響' : '放棄選擇' }}
              </button>
            </div>
          </RoomChoiceDialog>

          <div v-if="showSetupReveal" class="setup-reveal" role="status" aria-live="polite" @click.self="expediteSetupReveal">
            <div>
              <h2>{{ onlineMetadata?.capacity === 4 ? '隊伍與行動順序' : '行動順序' }}</h2>
              <div v-if="onlineMetadata?.capacity === 4" class="revealed-teams">
                <span v-for="team in activeTeams" :key="team">
                  <strong>{{ teamLabel(team) }}</strong>
                  {{ teamMembers(team).join('、') }}
                </span>
              </div>
              <ol>
                <li v-for="player in state.turnOrder" :key="player">{{ playerLabel(player) }}</li>
              </ol>
            </div>
          </div>

          </template>
        </BattlefieldBoard>

        <button
          v-if="latestVisibleEvent"
          ref="eventSheetTrigger"
          class="mobile-event-summary"
          type="button"
          aria-haspopup="dialog"
          :aria-expanded="eventSheetOpen"
          aria-controls="mobile-event-sheet"
          @click="openEventSheet"
        >
          <strong>戰局紀錄</strong>
          <span class="record-preview">
            <b>{{ latestVisibleEvent.title }}</b>
            <span v-if="latestVisibleEvent.summary">{{ latestVisibleEvent.summary }}</span>
          </span>
          <span v-if="recordHpChanges.length" class="record-hp-changes">
            <b v-for="change in recordHpChanges" :key="change.team" :class="{ healed: change.delta > 0 }">
              {{ change.label }} {{ change.delta > 0 ? '+' : '−' }}{{ Math.abs(change.delta) }} HP
            </b>
          </span>
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="m5 15 7-7 7 7" /></svg>
        </button>

        <aside class="game-sidebar">
          <section ref="desktopEventFeed" class="event-panel battle-glass">
            <div class="panel-title">
              <h2>戰局紀錄</h2>
            </div>
            <BattleRecordTimeline :groups="battleRecordGroups" :current-turn-number="currentBattleTurnNumber" />
          </section>
        </aside>
      </template>
      <WaitingRoomLayout v-else>
            <template #main>
                <h2>{{ activeRoomName }}</h2>
                <p>{{ waitingRoomSummary }}</p>
                <p v-if="onlineMetadata?.operationTimeLimitSeconds" class="muted">
                  限時模式 · 每次操作 {{ onlineMetadata.operationTimeLimitSeconds }} 秒
                </p>
                <p v-if="game.lockedDeckName.value" class="muted">
                  本局使用：{{ game.lockedDeckName.value }}
                </p>
                <p v-if="ordinaryRoomMode && !currentMember" class="muted">
                  開局前有空位時，會依觀戰順序自動補為玩家。
                </p>
                <RuleModuleSettings
                  v-if="ordinaryRoomMode"
                  :rule-version="onlineMetadata?.ruleVersion ?? '5.16'"
                  @update:rule-version="game.updateRuleModules(undefined, $event)"
                  :catalog="rulesCatalog.catalog.value?.ruleModules ?? []"
                  :enabled-rule-modules="onlineMetadata?.enabledRuleModules ?? []"
                  :is-owner="isRoomOwner"
                  :disabled="game.isLoading.value"
                  @update:enabled-rule-modules="updateWaitingRuleModules"
                />
                <p v-if="game.errorMessage.value || replayError" class="form-error" role="alert">
                  {{ game.errorMessage.value || replayError }}
                </p>
            </template>

            <template #tools>
                <button
                  v-if="ordinaryRoomMode && onlineMetadata?.access === 'private' && isRoomOwner && game.invitation.value"
                  class="invite-link"
                  type="button"
                  @click="copyInviteLink"
                >
                  複製邀請連結
                </button>
                <button v-if="game.savableReplay.value" class="ghost-button" type="button" :disabled="replaySaving || replaySaved" @click="saveCurrentReplay">
                  {{ replaySaved ? '已儲存' : replayError ? '重試儲存' : '儲存本局' }}
                </button>
            </template>

            <template #side>
                <div class="waiting-members" role="list" aria-label="玩家席位">
                  <span
                    v-for="(player, index) in onlinePlayers"
                    role="listitem"
                    :key="player"
                    :class="{ joined: Boolean(memberForPlayer(player)) || previewComputerSeat(player) }"
                  >
                    <span class="seat-name">{{ displayNames[player] ?? `席位 ${index + 1}` }}</span>
                    <small>{{ previewComputerSeat(player) ? '開局時由電腦補位' : waitingMemberStatus(memberForPlayer(player)) }}</small>
                    <button
                      v-if="ordinaryRoomMode && isRoomOwner && memberForPlayer(player) && !memberForPlayer(player)?.owner"
                      type="button"
                      :disabled="game.isLoading.value"
                      :aria-label="`移除 ${playerLabel(player)}`"
                      @click="removeWaitingPlayer(memberForPlayer(player)!.userId)"
                    >
                      移除
                    </button>
                  </span>
                </div>
                <ComputerSeatFill
                  v-if="ordinaryRoomMode && isRoomOwner"
                  v-model="fillWithComputers"
                  :vacancies="vacantSeatCount"
                  :disabled="game.isLoading.value"
                />
                <WaitingRoomSection
                  v-if="ordinaryRoomMode && onlineMetadata?.observers.length"
                  label="觀戰者"
                  :summary="`${onlineMetadata.observers.length} 位候補`"
                >
                  <div class="waiting-observer-pages">
                    <RoomPages :items="onlineMetadata.observers" label="觀戰者分頁" :mobile-size="5">
                      <template #heading><h3 tabindex="-1">觀戰者（依候補順序）</h3></template>
                      <template #default="{ items }">
                        <div class="waiting-observers" role="list" aria-label="觀戰者候補順序">
                          <span v-for="observer in items" :key="observer.userId" role="listitem">
                            <span>{{ observer.displayName }}</span>
                            <small>{{ observer.connected ? '已連線' : '離線' }}</small>
                            <button
                              v-if="isRoomOwner"
                              type="button"
                              :aria-label="`移除 ${observer.displayName}`"
                              :disabled="game.isLoading.value"
                              @click="removeWaitingPlayer(observer.userId)"
                            >移除</button>
                          </span>
                        </div>
                      </template>
                    </RoomPages>
                  </div>
                </WaitingRoomSection>
                <div v-if="ordinaryRoomMode" class="result-actions">
                  <button
                    v-if="isRoomOwner"
                    class="ghost-button"
                    type="button"
                    :disabled="game.isLoading.value"
                    @click="dissolveWaitingRoom"
                  >
                    解散
                  </button>
                  <button
                    v-else-if="currentMember"
                    class="ghost-button"
                    type="button"
                    :disabled="game.isLoading.value"
                    @click="leaveWaitingRoom"
                  >
                    離開
                  </button>
                  <button
                    v-if="isRoomOwner"
                    class="primary-button"
                    type="button"
                    :disabled="game.isLoading.value || !canStartOnlineRoom"
                    @click="startOnlineRoom"
                  >
                    開始遊戲 <span>→</span>
                  </button>
                  <button
                    v-else-if="currentMember"
                    class="primary-button"
                    type="button"
                    :disabled="game.isLoading.value || !roomConnected"
                    @click="game.toggleReady()"
                  >
                    {{ currentMember?.ready ? '取消準備' : '準備' }} <span>→</span>
                  </button>
                  <button
                    v-else
                    class="ghost-button"
                    type="button"
                    :disabled="game.isLoading.value"
                    @click="leaveWaitingRoom"
                  >離開觀戰</button>
                </div>
                <CompetitionReadyControls
                  :submit-ready="game.setCompetitionReady"
                  v-if="competitionRoomMode.kind === 'competition' && roomWaiting && currentMember"
                  :game-id="roomCode"
                  :mode="competitionRoomMode"
                  :session-user-id="session.userId.value || null"
                  :room-status="onlineMetadata?.status ?? null"
                  :member-user-id="currentMember.userId"
                  :member-ready="currentMember.ready"
                  :member-connected="currentMember.connected"
                  :socket-connected="roomConnected"
                  :loading="game.isLoading.value"
                  @refresh="game.refreshOnlineGame()"
                />
                <p
                  v-else-if="competitionRoomMode.kind === 'competition' && roomWaiting"
                  class="muted"
                  role="status"
                >
                  {{ session.userId.value ? '目前登入帳號不屬於此場競賽的固定參賽席位。' : '請登入固定參賽者帳號後重新查詢房間。' }}
                </p>
            </template>
      </WaitingRoomLayout>
    </div>

      <Teleport to="body">
        <div v-if="eventSheetOpen" class="event-sheet-portal">
          <button class="event-sheet-backdrop" type="button" tabindex="-1" aria-label="關閉戰局紀錄" @click="closeEventSheet" />
          <section
            id="mobile-event-sheet"
            class="event-sheet"
            role="dialog"
            aria-modal="true"
            aria-labelledby="mobile-event-sheet-title"
            @keydown.stop="handleEventSheetKeydown"
          >
            <header>
              <h2 id="mobile-event-sheet-title">戰局紀錄</h2>
              <button ref="eventSheetClose" type="button" aria-label="關閉戰局紀錄" @click="closeEventSheet">×</button>
            </header>
            <button v-if="unseenEventCount" class="new-event-button" type="button" @click="scrollEventSheetToBottom">
              {{ unseenEventCount }} 筆新紀錄
            </button>
            <div ref="eventSheetFeed" class="event-sheet-feed" @scroll.passive="updateEventSheetFollow">
              <BattleRecordTimeline :groups="battleRecordGroups" :current-turn-number="currentBattleTurnNumber" />
            </div>
          </section>
        </div>
      </Teleport>
  </main>
</template>

<script setup lang="ts">
import type {
  CardInstanceId,
  Element,
  PlayableAction,
  PlayerId,
  PublicCard,
  PublicGameState,
  SecretStrategy,
  SecretStrategyOption,
  StarKind,
  TeamId,
  ViewerId,
} from '~/types/fewfc'
import { gameRoomPlayerLabels, type GameRoomMember, type GameRoomResponse } from '#shared/game-room'
import { useBattleActionHint } from '~/composables/useBattleActionHint'
import ComputerSeatFill from '~/components/ComputerSeatFill.vue'
import RoomPages from '~/components/RoomPages.vue'
import WaitingRoomSection from '~/components/WaitingRoomSection.vue'
import RoomOperationClock from '~/components/RoomOperationClock.vue'
import RoomChoiceDialog from '~/components/RoomChoiceDialog.vue'
import { createRuleModulePolicy, presentationForRuleModule } from '#shared/utils/rule-modules'
import { pendingDrawStatus, presentPendingChoice } from '~/lib/pending-choice-presentation'
import { presentDirectSecretStrategyAction, presentDiscardRetrievalAction, presentPlayableAction, presentSecretStrategyOption } from '~/lib/action-detail-presentation'
import { splitEarthChoiceKey, usesSplitEarthFormationGroups } from '#shared/utils/split-earth-formation-choice'
import { roomRouteResult } from '~/lib/navigation'
import { cardChoiceDraftCount, chainChoiceAnswer, isImmediateCardChoice, toggleChoiceCard } from '~/lib/pending-choice-interaction'
import { secretStrategyDraftAction, secretStrategyOptionStrategy } from '~/lib/secret-strategy-draft'
import { sheepReturnCards } from '~/lib/pouch-choice'
import { useLayoutNotifications } from '~/lib/player-notifications-context'
import { useRulesCatalog } from '~/lib/rules-catalog'
import { presentApiError } from '~/lib/api-error-presentation'
import { waitingRoomAnnouncement } from '~/lib/room-accessibility'
import { competitionWaitingMemberStatus } from '~/lib/competition-ready'
import { abilityLevelPicker } from '~/lib/ability-level-picker'
import { battleRecordContentRevision, scrollBattleRecordToLatest } from '~/lib/battle-record-scroll'
import { battleHpChanges } from '~/lib/battlefield-presentation'
import { battleRecordCurrentTurnNumber } from '~/lib/battle-record-timeline'
import {
  completeVirtualFormationCardOffer,
  isVirtualFormationCardOffer,
  professionAbilityOfferKey,
  type VirtualFormationCardOffer,
} from '~/lib/profession-ability-input'

const HAND_SHORTCUT_KEYS = ['1', '2', '3', '4', '5'] as const
const ABILITY_SHORTCUT_KEYS = [...'qwertyuiop'] as const
const ACTION_SHORTCUT_KEYS = [...'asdfghjkl'] as const

function shortcutLabel(keys: readonly string[], index: number) {
  return keys[index]?.toUpperCase()
}

const route = useRoute()
const router = useRouter()
const session = usePlayerSession()
const notifications = useLayoutNotifications()
const rulesCatalog = useRulesCatalog()
const ruleModulePolicy = computed(() => createRuleModulePolicy(rulesCatalog.catalog.value?.ruleModules ?? []))
const routeReady = ref(false)
const roomRouteError = ref('')
const roomCode = ref('')
const replaySaving = ref(false)
const replaySaved = ref(false)
const replayError = ref('')
const battlefield = ref<{
  root: HTMLElement | null
  hasOpenDetail: () => boolean
  closeDetail: () => void
  captureCardFlights: (cardIds: readonly number[]) => Array<{ cardId: number, src: string, left: number, top: number, width: number, height: number }>
  animateCardFlights: (flights: readonly { cardId: number, src: string, left: number, top: number, width: number, height: number }[]) => void
} | null>(null)
const detailsOpen = ref(false)

const viewer = ref<ViewerId>('observer')
const game = useGameRoom(viewer)
const state = game.state
const battleLayoutStyle = computed(() => ({
  '--battle-page-background': `url('/backgrounds/${state.value.environment?.toLowerCase() ?? 'void'}.webp')`,
}))
const splendorPicker = computed(() => abilityLevelPicker(
  game.playableAbilities.value,
  'useSpiritSkill',
  'Splendor',
))
const darkSpiritPicker = computed(() => abilityLevelPicker(
  game.playableAbilities.value,
  'activateProfessionAbility',
  'dark:dark-spirit',
))
const directPlayableAbilities = computed(() => (
  game.playableAbilities.value.filter(
    ability => (ability.type !== 'useSpiritSkill' || ability.id !== 'Splendor')
      && (ability.type !== 'activateProfessionAbility' || ability.id !== 'dark:dark-spirit'),
  )
))
const ownDeckCards = computed<PublicCard[]>(() => {
  if (viewer.value === 'observer') return []
  const cards = state.value.playerDecks.find(entry => entry.player === viewer.value)?.cards
  return cards?.kind === 'known' ? cards.cards : []
})

function chooseInitialPouchCard(card: CardInstanceId | undefined) {
  if (card !== undefined) game.chooseInitialPouch(card)
}
type PouchStrategyAction = {
  label: string
  detail: string
  strategy: SecretStrategy
  requirement: SecretStrategyOption
}
const pouchStrategyActions = computed<PouchStrategyAction[]>(() => {
  if (viewer.value === 'observer') return []
  const pouch = state.value.pouches.find(entry => entry.owner === viewer.value)?.card
  if (!pouch) return []
  const requirements = game.playableSecretStrategies.value
    .filter(requirement => requirement.sourceCard === pouch.id)
  return requirements.map((requirement) => {
    const strategy = secretStrategyOptionStrategy(requirement)
    return {
      label: `秘計‧${strategyLabel(strategy)}`,
      detail: presentDirectSecretStrategyAction(requirement),
      strategy,
      requirement,
    }
  })
})
const directAbilityShortcutOffset = computed(() => pouchStrategyActions.value.length)
const darkSpiritShortcutIndex = computed(() => (
  directAbilityShortcutOffset.value + directPlayableAbilities.value.length
))
const splendorShortcutIndex = computed(() => (
  darkSpiritShortcutIndex.value + Number(Boolean(darkSpiritPicker.value))
))
const discardRetrievalShortcutIndex = computed(() => (
  splendorShortcutIndex.value + Number(Boolean(splendorPicker.value))
))
const pouchChoiceKind = ref<'chain' | 'sheep' | null>(null)
const secretStrategyDraft = ref<SecretStrategyOption | null>(null)
const secretStrategyTargetSelection = ref<PlayerId | null>(null)
const secretStrategyStarSelection = ref<StarKind | null>(null)
const secretStrategyBreakStar = ref(false)
const secretStrategyRetreatSelection = ref<CardInstanceId | 'clearEnvironment' | null>(null)
const pouchDeckSelection = ref<number[]>([])
const pouchDiscardSelection = ref<number[]>([])
const pouchOwnerSelection = ref<PlayerId | null>(null)
const chainStrategySelection = ref<SecretStrategy | null>(null)
const strategyTargetSelection = ref<PlayerId | null>(null)
const strategyStarSelection = ref<StarKind | null>(null)
const strategyBreakStar = ref(false)
const strategyDiscardCard = ref<number | null>(null)
const pouchSwapRequiredCount = ref(0)
const pouchSwapDeckCards = ref<number[]>([])
const pouchSwapDiscardCards = ref<number[]>([])
const ownDiscardCards = computed(() => {
  if (viewer.value === 'observer') return []
  return state.value.playerDiscards.find(entry => entry.player === viewer.value)?.cards ?? []
})
const ownHandCards = computed(() => {
  if (viewer.value === 'observer') return []
  const hand = state.value.hands.find(entry => entry.player === viewer.value)?.cards
  return hand?.kind === 'known' ? hand.cards : []
})
const chainPouchOwners = computed(() => {
  const choice = state.value.pendingChoice
  return choice?.visibility === 'visible' && choice.choice.type === 'chain'
    ? choice.choice.pouchOwners
    : []
})
const effectiveChainPouchOwner = computed(() => (
  pouchOwnerSelection.value
  ?? (chainPouchOwners.value.length === 1 ? chainPouchOwners.value[0] ?? null : null)
))
const chainPouchCard = computed(() => (
  pouchChoiceKind.value === 'chain' && pouchDeckSelection.value.length >= 1
    ? chainPouchCards.value.find(card => card.id === pouchDeckSelection.value[0]) ?? null
    : null
))
const chainTriggerCard = computed(() => (
  pouchChoiceKind.value === 'chain' && pouchDeckSelection.value.length === 2
    ? chainPouchCards.value.find(card => card.id === pouchDeckSelection.value[1]) ?? null
    : null
))
const chainPouchCards = computed(() => (
  (state.value.pendingChoice?.visibility === 'visible'
    && state.value.pendingChoice.choice.type === 'chain'
    ? state.value.pendingChoice.choice.deckCards
    : ownDeckCards.value
  )
))
const chainTriggerCards = computed(() => chainPouchCards.value)
const pouchSwapSelectableDeckCards = computed(() => {
  const choice = state.value.pendingChoice
  const cards = choice?.visibility === 'visible' && choice.choice.type === 'sheepStealing'
    ? choice.choice.deckCards
    : ownDeckCards.value
  return cards.filter(card => pouchSwapDeckCards.value.includes(card.id))
})
const pouchSwapReturnCards = computed(() => sheepReturnCards(
  pouchSwapDiscardCards.value,
  ownDiscardCards.value,
  ownDeckCards.value,
  pouchDeckSelection.value,
))
const chainStrategyOptions = computed(() => {
  const card = chainTriggerCard.value
  if (!card) return []
  const choice = state.value.pendingChoice
  if (choice?.visibility !== 'visible' || choice.choice.type !== 'chain') return []
  return choice.choice.strategyOptions
    .filter(option => option.sourceCard === card.id)
})
const selectedChainStrategyAction = computed(() => chainStrategyOptions.value.find(
  option => secretStrategyOptionStrategy(option) === chainStrategySelection.value,
) ?? null)
const chainStrategyDecision = computed(() => {
  const option = selectedChainStrategyAction.value
  return option
    ? secretStrategyDraftAction(option, {
        targetPlayer: strategyTargetSelection.value,
        star: strategyStarSelection.value,
        breakStar: strategyBreakStar.value,
        retreat: strategyDiscardCard.value ?? 'clearEnvironment',
      })
    : undefined
})
const secretStrategyAction = computed(() => {
  const draft = secretStrategyDraft.value
  return draft
    ? secretStrategyDraftAction(draft, {
        targetPlayer: secretStrategyTargetSelection.value,
        star: secretStrategyStarSelection.value,
        breakStar: secretStrategyBreakStar.value,
        retreat: secretStrategyRetreatSelection.value,
      })
    : undefined
})
const canSubmitSecretStrategyDraft = computed(() => secretStrategyAction.value !== undefined)
const canSubmitPouchChoice = computed(() => {
  if (pouchChoiceKind.value === 'sheep') {
    const count = pouchSwapRequiredCount.value
    return count > 0
      && pouchDeckSelection.value.length === count
      && pouchDiscardSelection.value.length === count
      && containsSelectedCards(pouchSwapSelectableDeckCards.value, pouchDeckSelection.value)
      && containsSelectedCards(pouchSwapReturnCards.value, pouchDiscardSelection.value)
  }
  if (pouchChoiceKind.value !== 'chain'
    || !effectiveChainPouchOwner.value
    || pouchDeckSelection.value.length < 1
    || pouchDeckSelection.value.length > 2) return false
  if (pouchDeckSelection.value.length === 1) return true
  return chainStrategyDecision.value !== undefined
})

function containsSelectedCards(cards: PublicCard[], selected: CardInstanceId[]): boolean {
  const candidateIds = new Set(cards.map(card => card.id))
  return selected.every(card => candidateIds.has(card))
}

function resetPouchChoice() {
  pouchChoiceKind.value = null
  pouchDeckSelection.value = []
  pouchDiscardSelection.value = []
  pouchOwnerSelection.value = null
  chainStrategySelection.value = null
  strategyTargetSelection.value = null
  strategyStarSelection.value = null
  strategyBreakStar.value = false
  strategyDiscardCard.value = null
  pouchSwapRequiredCount.value = 0
  pouchSwapDeckCards.value = []
  pouchSwapDiscardCards.value = []
}

function resetSecretStrategyDraft() {
  secretStrategyDraft.value = null
  secretStrategyTargetSelection.value = null
  secretStrategyStarSelection.value = null
  secretStrategyBreakStar.value = false
  secretStrategyRetreatSelection.value = null
}

function togglePouchCard(
  kind: 'pouchDeck' | 'pouchDiscard',
  card: number,
  maximum: number,
) {
  const selection = {
    pouchDeck: pouchDeckSelection,
    pouchDiscard: pouchDiscardSelection,
  }[kind]
  selection.value = toggleChoiceCard(selection.value, card, maximum)

  if (kind === 'pouchDeck') {
    const available = new Set(pouchSwapReturnCards.value.map(candidate => candidate.id))
    pouchDiscardSelection.value = pouchDiscardSelection.value.filter(id => available.has(id))
  }
}

function chooseChainPouchCard(card: CardInstanceId) {
  pouchDeckSelection.value = [card]
  resetChainStrategyChoice()
}

function chooseChainTriggerCard(card: CardInstanceId) {
  const pouch = pouchDeckSelection.value[0]
  if (pouch === undefined) return

  pouchDeckSelection.value = [pouch, card]
  resetChainStrategyChoice()
}

function clearChainPouchCard() {
  pouchDeckSelection.value = []
  resetChainStrategyChoice()
}

function clearChainTriggerCard() {
  pouchDeckSelection.value = pouchDeckSelection.value.slice(0, 1)
  resetChainStrategyChoice()
}

function resetChainStrategyChoice() {
  chainStrategySelection.value = null
  strategyTargetSelection.value = null
  strategyStarSelection.value = null
  strategyBreakStar.value = false
  strategyDiscardCard.value = null
}

function selectChainStar(star: StarKind, breakStar: boolean) {
  strategyStarSelection.value = star
  strategyBreakStar.value = breakStar
}

function startPouchAction(action: PouchStrategyAction) {
  if (action.requirement.type === 'noInput' || action.requirement.type === 'sheepStealing') {
    const decision = secretStrategyDraftAction(action.requirement, {})
    if (decision) void game.triggerSecretStrategy(decision)
    return
  }

  resetSecretStrategyDraft()
  secretStrategyDraft.value = action.requirement
}

async function submitSecretStrategyDraft() {
  const action = secretStrategyAction.value
  if (!action) return

  if (await game.triggerSecretStrategy(action)) {
    resetSecretStrategyDraft()
  }
}

function visibleHandCardIds(player: NonNullable<typeof state.value.currentPlayer>): Set<number> {
  const cards = state.value.hands.find(hand => hand.player === player)?.cards
  if (!cards) return new Set()
  if (cards.kind === 'known') return new Set(cards.cards.map(card => card.id))
  if (cards.kind === 'partiallyKnown') return new Set(cards.cards.flatMap(card => card ? [card.id] : []))
  return new Set()
}

async function submitPlayableAction(action: PlayableAction): Promise<boolean> {
  const player = state.value.currentPlayer
  const actionCards = 'cards' in action ? [...action.cards] : []
  if (action.type === 'useSpiritSkill' && action.selectedCard !== null) actionCards.push(action.selectedCard)
  const visibleBefore = player ? visibleHandCardIds(player) : new Set<number>()
  const candidates = [...new Set(actionCards)].filter(card => visibleBefore.has(card))
  const capturedFlights = battlefield.value?.captureCardFlights(candidates) ?? []

  const submitted = await game.performPlayableAction(action)
  if (!submitted || !player || !capturedFlights.length) return submitted

  const visibleAfter = visibleHandCardIds(player)
  const consumedFlights = capturedFlights.filter(flight => !visibleAfter.has(flight.cardId))
  battlefield.value?.animateCardFlights(consumedFlights)
  return true
}

function startPlayableAction(action: PlayableAction) {
  if (action.type === 'performFormation' && action.id === 'pouch:chain') {
    resetPouchChoice()
    void submitPlayableAction(action).then((submitted) => {
      if (submitted) {
        pouchChoiceKind.value = 'chain'
      }
    })
    return
  }
  void submitPlayableAction(action)
}

function openPendingChoiceFromDetails() {
  battlefield.value?.closeDetail()
}

async function submitPouchChoice() {
  if (!canSubmitPouchChoice.value) return
  if (pouchChoiceKind.value === 'sheep') {
    const submitted = await game.answerSheepStealingChoice(
      pouchDeckSelection.value,
      pouchDiscardSelection.value,
    )
    if (submitted !== false) resetPouchChoice()
    return
  }
  const owner = effectiveChainPouchOwner.value
  const pouchCard = pouchDeckSelection.value[0]
  if (!owner || pouchCard === undefined) return
  const trigger = pouchDeckSelection.value[1]
  const decision = trigger ? chainStrategyDecision.value : undefined
  if (trigger && !decision) return
  const submitted = await game.answerChainChoice(chainChoiceAnswer({
    decision: decision
      ? { type: 'placeAndTrigger', pouchOwner: owner, pouchCard, decision }
      : { type: 'placeOnly', pouchOwner: owner, pouchCard },
  }))
  const nextChoice = state.value.pendingChoice
  if (
    submitted
    && (nextChoice?.visibility !== 'visible' || nextChoice.choice.type !== 'sheepStealing')
  ) resetPouchChoice()
}

watch(
  [
    () => state.value.pendingChoice,
    () => game.pendingChoiceDraftEpoch.value,
  ],
  ([choice, draftEpoch], [, previousDraftEpoch]) => {
    if (draftEpoch !== previousDraftEpoch) resetPouchChoice()
    if (!choice || choice.visibility !== 'visible' || viewer.value !== choice.player) {
      if (pouchChoiceKind.value) resetPouchChoice()
      return
    }
    if (choice.choice.type === 'chain') {
      pouchChoiceKind.value = 'chain'
      pouchOwnerSelection.value ??= choice.choice.pouchOwners[0] ?? null
      return
    }
    if (choice.choice.type === 'sheepStealing') {
      pouchChoiceKind.value = 'sheep'
      pouchDeckSelection.value = []
      pouchDiscardSelection.value = []
      pouchSwapRequiredCount.value = 2
      pouchSwapDeckCards.value = choice.choice.deckCards.map(card => card.id)
      pouchSwapDiscardCards.value = [
        ...choice.choice.discardCards.map(card => card.id),
        ...choice.choice.deckCards.map(card => card.id),
      ]
    }
  },
)

watch(
  [
    viewer,
    () => state.value.currentPlayer,
    () => state.value.pendingChoice,
    () => game.connectionState.value,
    () => game.playableSecretStrategies.value,
  ],
  () => {
    if (secretStrategyDraft.value) resetSecretStrategyDraft()
  },
)

const { actionDetail, actionHint, hideActionDetail } = useBattleActionHint()
const discardRetrievalDetail = computed(() => {
  const action = game.playableDiscardRetrieval.value
  return action?.detail ? presentDiscardRetrievalAction(action) : ''
})
const splendorMenuOpen = ref(false)
const splendorMenuTrigger = ref<HTMLButtonElement | null>(null)
const darkSpiritMenuOpen = ref(false)
const darkSpiritMenuTrigger = ref<HTMLButtonElement | null>(null)
const virtualFormationCardDraft = ref<VirtualFormationCardOffer | null>(null)
const virtualFormationCardDialog = ref<HTMLElement | null>(null)
let virtualFormationCardReturnFocus: HTMLElement | null = null
const showSetupReveal = ref(false)
const eventSheetOpen = ref(false)
const eventSheetTrigger = ref<HTMLButtonElement | null>(null)
const eventSheetClose = ref<HTMLButtonElement | null>(null)
const eventSheetFeed = ref<HTMLElement | null>(null)
const desktopEventFeed = ref<HTMLElement | null>(null)
const eventSheetFollowing = ref(true)
const unseenEventCount = ref(0)

watch(
  [
    viewer,
    () => state.value.currentPlayer,
    () => state.value.turnNumber,
    () => state.value.phase,
    () => game.connectionState.value,
    () => game.playableAbilities.value
      .filter(ability => ability.type === 'activateProfessionAbility')
      .map(professionAbilityOfferKey)
      .join('|'),
  ],
  () => {
    const draft = virtualFormationCardDraft.value
    if (!draft) return

    const draftKey = professionAbilityOfferKey(draft)
    const stillOffered = game.playableAbilities.value.some(ability => (
      ability.type === 'activateProfessionAbility'
      && professionAbilityOfferKey(ability) === draftKey
    ))
    if (
      game.connectionState.value !== 'connected'
      || viewer.value !== state.value.currentPlayer
      || state.value.status !== 'InProgress'
      || state.value.phase !== 'ActiveEffects'
      || Boolean(state.value.pendingChoice)
      || draft.cards.length !== game.selectedCards.value.length
      || draft.cards.some(card => !game.selectedCards.value.includes(card))
      || !stillOffered
    ) {
      closeVirtualFormationCardDraft(false)
    }
  },
)

const ruleGroupLabels = {
  optional: '選用規則',
  advanced: '進階規則',
  theme: '主題規則',
}
const ruleGroups = computed(() => (['optional', 'advanced', 'theme'] as const).map(id => ({
  id,
  label: ruleGroupLabels[id],
  rules: ruleModulePolicy.value.modules
    .map(module => ({
      id: module.id,
      ...presentationForRuleModule(module.id),
      group: module.category,
    }))
    .filter(module => module.group === id),
})))
const ruleLabelById = computed(() => new Map<string, string>(
  ruleGroups.value.flatMap(group => group.rules).map(rule => [rule.id, rule.label]),
))
const onlineMetadata = computed(() => game.metadata.value)
const activeRoomName = computed(() => onlineMetadata.value?.name ?? '')
const waitingRoomSummary = computed(() => game.invitation.value
  ? `房號 ${game.invitation.value.roomCode} · ${waitingStatusText.value}`
  : waitingStatusText.value)
const competitionRoomMode = computed(() => game.competitionMode.value)
const ordinaryRoomMode = computed(() => competitionRoomMode.value.kind === 'ordinary')
const invalidCompetitionMode = computed(() => competitionRoomMode.value.kind === 'invalid')
const competitionReturnPath = computed(() => competitionRoomMode.value.kind === 'competition'
  ? `/competitions/${encodeURIComponent(competitionRoomMode.value.context.competitionId)}`
  : null)
const roomWaiting = computed(() => onlineMetadata.value?.status === 'Waiting')
const gameFinished = computed(() => state.value.status === 'Finished')
watch(gameFinished, finished => {
  if (finished && state.value.gameConclusion?.causes.some(cause => cause.type === 'roomTimeExpired')) {
    battlefield.value?.closeDetail()
    expediteSetupReveal()
  }
})
const firstPlayer = computed<PlayerId | null>(() => (
  roomWaiting.value ? null : state.value.turnOrder[0] ?? null
))
const onlinePlayers = computed(() => onlineMetadata.value?.players ?? [])
const fillWithComputers = ref(false)
const vacantSeatCount = computed(() => onlineMetadata.value
  ? onlineMetadata.value.capacity - onlineMetadata.value.members.length
  : 0)
watch([roomCode, roomWaiting], () => { fillWithComputers.value = false })
const waitingStatusText = computed(() => `${onlineMetadata.value?.members.length ?? 0} / ${onlineMetadata.value?.players.length ?? 0} 玩家 · ${onlineMetadata.value?.observers.length ?? 0} 位觀戰者`)
const currentMember = computed(() => onlineMetadata.value?.members.find(
  (member) => member.userId === session.userId.value,
))
const waitingAnnouncement = ref('')
watch(onlineMetadata, (metadata, previous) => {
  const change = waitingRoomAnnouncement(previous, metadata, competitionRoomMode.value)
  if (change || !roomWaiting.value || metadata?.gameId !== previous?.gameId) {
    waitingAnnouncement.value = change
  }
  viewer.value = metadata?.members.find(member => member.userId === session.userId.value)?.player
    ?? 'observer'
})
const ownPlayer = computed(() => currentMember.value?.player ?? '')
const isRoomOwner = computed(() => currentMember.value?.owner === true)
const competitionInteractionLocked = ref(false)
watch(() => [route.params.gameId, session.userId.value, competitionRoomMode.value.kind] as const,
  () => { competitionInteractionLocked.value = false })
const roomConnected = computed(() => game.connectionState.value === 'connected' && !competitionInteractionLocked.value)
const displayNames = computed<Record<string, string>>(() => Object.fromEntries(
  (onlineMetadata.value ? gameRoomPlayerLabels(onlineMetadata.value) : []).map(({ player, displayName }) => [player, displayName]),
))
const connectedPlayers = computed(() => [
  ...(onlineMetadata.value?.members ?? []).filter(member => member.connected).map(member => member.player),
  ...(onlineMetadata.value?.computerPlayers ?? []),
])
const battleRecordGroups = computed(() => {
  const record = game.battleRecord.value
  const groups = [
    { id: 'preparation', title: '對局準備', turnNumber: null, entries: record.preparation.entries },
    ...record.turns.map(group => ({ id: `turn-${group.turnNumber}`, title: group.title, turnNumber: group.turnNumber, entries: group.entries })),
  ].filter(group => group.id !== 'preparation' || group.entries.length > 0)
  const turnNumber = currentBattleTurnNumber.value
  if (turnNumber !== null && !groups.some(group => group.turnNumber === turnNumber)) {
    groups.push({
      id: `turn-${turnNumber}`,
      title: `第 ${turnNumber} 回合 · ${playerLabel(state.value.currentPlayer)}的回合`,
      turnNumber,
      entries: [],
    })
  }
  return groups
})
const currentBattleTurnNumber = computed(() => battleRecordCurrentTurnNumber(state.value.status, state.value.turnNumber))
const latestVisibleEvent = computed(() => battleRecordGroups.value.flatMap(group => group.entries).at(-1) ?? null)
// 同一局公開狀態的淨變化只跟隨本次可見紀錄，不由事件順序推算個別傷害。
const recordHpChanges = ref<ReturnType<typeof battleHpChanges>>([])
watch([() => onlineMetadata.value?.gameInstanceId, state, latestVisibleEvent], ([id, current, event], [previousId, previous, last]) => {
  if (!id || id !== previousId || !event || !last) {
    recordHpChanges.value = []
  } else if (event.id !== last.id || event.title !== last.title || event.summary !== last.summary) {
    recordHpChanges.value = battleHpChanges(previous.hp, current, ownPlayer.value)
  }
})
const canStartOnlineRoom = computed(() => {
  const metadata = onlineMetadata.value

  return Boolean(
    metadata
    && roomConnected.value
    && (metadata.members.length === metadata.capacity || fillWithComputers.value)
    && metadata.members.every((member) => member.connected)
    && metadata.members.every((member) => member.owner || member.ready),
  )
})
const activeTeams = computed(() => [...new Set(state.value.players.map((player) => player.team))])
const showSkip = computed(() => (
  roomConnected.value
  && game.playablePass.value !== null
))
let setupRevealTimer: ReturnType<typeof setTimeout> | undefined

function expediteSetupReveal() {
  if (!showSetupReveal.value) return
  clearTimeout(setupRevealTimer)
  showSetupReveal.value = false
}

function resetRoomRouteState() {
  clearTimeout(setupRevealTimer)
  roomCode.value = ''
  viewer.value = 'observer'
  replaySaving.value = false
  replaySaved.value = false
  replayError.value = ''
  resetPouchChoice()
  resetSecretStrategyDraft()
  hideActionDetail()
  splendorMenuOpen.value = false
  splendorMenuTrigger.value = null
  darkSpiritMenuOpen.value = false
  darkSpiritMenuTrigger.value = null
  virtualFormationCardDraft.value = null
  virtualFormationCardDialog.value = null
  virtualFormationCardReturnFocus = null
  showSetupReveal.value = false
  eventSheetOpen.value = false
  eventSheetFollowing.value = true
  unseenEventCount.value = 0
}

function closeSplendorMenu(returnFocus = false) {
  if (!splendorMenuOpen.value) {
    return
  }

  splendorMenuOpen.value = false
  if (returnFocus) {
    void nextTick(() => splendorMenuTrigger.value?.focus())
  }
}

function closeDarkSpiritMenu(returnFocus = false) {
  if (!darkSpiritMenuOpen.value) {
    return
  }

  darkSpiritMenuOpen.value = false
  if (returnFocus) {
    void nextTick(() => darkSpiritMenuTrigger.value?.focus())
  }
}

function menuButtons(id: string) {
  return Array.from(document.getElementById(id)?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [])
}

function focusOpenedSpiritMenu(id: string) {
  void nextTick(() => menuButtons(id)[0]?.focus())
}

function toggleDarkSpiritMenu() {
  closeSplendorMenu()
  darkSpiritMenuOpen.value = !darkSpiritMenuOpen.value
  if (darkSpiritMenuOpen.value) focusOpenedSpiritMenu('dark-spirit-level-menu')
}

function toggleSplendorMenu() {
  closeDarkSpiritMenu()
  splendorMenuOpen.value = !splendorMenuOpen.value
  if (splendorMenuOpen.value) focusOpenedSpiritMenu('splendor-level-menu')
}

function handleSpiritMenuKeydown(event: KeyboardEvent, menu: 'dark' | 'splendor') {
  if (event.key === 'Escape') {
    event.preventDefault()
    if (menu === 'dark') closeDarkSpiritMenu(true)
    else closeSplendorMenu(true)
    return
  }
  if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return
  const id = menu === 'dark' ? 'dark-spirit-level-menu' : 'splendor-level-menu'
  const buttons = menuButtons(id)
  if (!buttons.length) return
  event.preventDefault()
  const current = buttons.indexOf(document.activeElement as HTMLButtonElement)
  const next = event.key === 'Home'
    ? 0
    : event.key === 'End'
      ? buttons.length - 1
      : (current + (event.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length
  buttons[next]?.focus()
}

function startSplendorAction(ability: PlayableAction) {
  closeSplendorMenu(true)
  void submitPlayableAction(ability)
}

function startDarkSpiritAction(ability: PlayableAction) {
  closeDarkSpiritMenu(true)
  void submitPlayableAction(ability)
}

function startDirectAbility(
  ability: Extract<PlayableAction, { type: 'activateProfessionAbility' | 'useSpiritSkill' }>,
) {
  if (ability.type !== 'activateProfessionAbility' || !isVirtualFormationCardOffer(ability)) {
    void submitPlayableAction(ability)
    return
  }

  virtualFormationCardReturnFocus = document.activeElement instanceof HTMLElement
    ? document.activeElement
    : null
  virtualFormationCardDraft.value = ability
  void nextTick(() => {
    virtualFormationCardDialog.value
      ?.querySelector<HTMLButtonElement>('.virtual-formation-card-option')
      ?.focus()
  })
}

function closeVirtualFormationCardDraft(returnFocus = true) {
  if (!virtualFormationCardDraft.value) {
    return
  }

  const focusTarget = virtualFormationCardReturnFocus
  virtualFormationCardDraft.value = null
  virtualFormationCardReturnFocus = null
  if (returnFocus) {
    void nextTick(() => focusTarget?.focus())
  }
}

function chooseVirtualFormationCard(element: Element, level: number) {
  const draft = virtualFormationCardDraft.value
  if (!draft || game.isLoading.value || !roomConnected.value) {
    return
  }
  const completed = completeVirtualFormationCardOffer(draft, element, level)
  if (!completed) {
    return
  }

  closeVirtualFormationCardDraft(false)
  void submitPlayableAction(completed)
}

function handlePageClick() {
  battlefield.value?.closeDetail()
  closeSplendorMenu()
  closeDarkSpiritMenu()
}

function openEventSheet() {
  eventSheetOpen.value = true
  eventSheetFollowing.value = true
  unseenEventCount.value = 0
  void nextTick(() => {
    scrollEventSheetToBottom()
    eventSheetClose.value?.focus()
  })
}

function closeEventSheet() {
  if (!eventSheetOpen.value) return
  eventSheetOpen.value = false
  void nextTick(() => eventSheetTrigger.value?.focus())
}

function scrollEventSheetToBottom() {
  const feed = eventSheetFeed.value
  if (feed) feed.scrollTop = feed.scrollHeight
  eventSheetFollowing.value = true
  unseenEventCount.value = 0
}

function updateEventSheetFollow() {
  const feed = eventSheetFeed.value
  if (!feed) return
  eventSheetFollowing.value = feed.scrollHeight - feed.scrollTop - feed.clientHeight < 20
  if (eventSheetFollowing.value) unseenEventCount.value = 0
}

function handleEventSheetKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.preventDefault()
    closeEventSheet()
    return
  }
  if (event.key !== 'Tab') return
  const focusable = Array.from(document.querySelectorAll<HTMLElement>(
    '#mobile-event-sheet button:not([disabled]), #mobile-event-sheet [href], #mobile-event-sheet [tabindex]:not([tabindex="-1"])',
  ))
  if (!focusable.length) return
  const first = focusable[0]!
  const last = focusable.at(-1)!
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault()
    first.focus()
  }
}

function targetsEditableControl(target: EventTarget | null) {
  return target instanceof HTMLInputElement
    || target instanceof HTMLTextAreaElement
    || target instanceof HTMLSelectElement
    || (target instanceof HTMLElement && target.isContentEditable)
}

function shortcutHasModifier(event: KeyboardEvent) {
  return event.metaKey || event.ctrlKey || event.altKey || event.shiftKey
}

function hasKeyboardBlockingLayer() {
  return Boolean(
    battlefield.value?.hasOpenDetail()
    || virtualFormationCardDraft.value
    || darkSpiritMenuOpen.value
    || splendorMenuOpen.value
    || secretStrategyDraft.value
    || pouchChoiceKind.value
    || state.value.pendingChoice
    || state.value.pendingRandomness
    || showSetupReveal.value,
  )
}

function isMainShortcutContext() {
  return onlineMetadata.value?.status === 'Active'
    && state.value.status === 'InProgress'
    && state.value.phase === 'ActiveEffects'
    && viewer.value === state.value.currentPlayer
    && roomConnected.value
    && !hasKeyboardBlockingLayer()
}

function canUseHandShortcut() {
  return isMainShortcutContext()
    && !game.isSubmittingCommand.value
    && (!game.isLoading.value || game.isQueryingPlayableActions.value)
}

function canUseCommandShortcut() {
  return isMainShortcutContext()
    && !game.isLoading.value
    && !game.isSubmittingCommand.value
    && !game.isQueryingPlayableActions.value
}

function shortcutButton(group: 'ability' | 'action', index: number) {
  const buttons = battlefield.value?.root?.querySelectorAll<HTMLButtonElement>(
    `button[data-keyboard-shortcut="${group}"]`,
  )
  if (!buttons) return undefined

  return Array.from(buttons)
    .filter(button => !button.disabled && button.getClientRects().length > 0)[index]
}

function randomIndex(length: number) {
  const uint32Range = 2 ** 32
  const acceptedRange = uint32Range - (uint32Range % length)
  const sample = new Uint32Array(1)
  let value: number

  do {
    crypto.getRandomValues(sample)
    value = sample[0]!
  } while (value >= acceptedRange)

  return value % length
}

function triggerKeyboardShortcut(event: KeyboardEvent) {
  if (event.repeat || shortcutHasModifier(event) || targetsEditableControl(event.target)) {
    return false
  }

  const key = event.key.toLowerCase()
  if (
    key === 'r'
    && state.value.status === 'Preparing'
    && game.interaction.value.canChooseInitialPouch
    && viewer.value !== 'observer'
    && roomConnected.value
    && !game.isLoading.value
    && ownDeckCards.value.length > 0
  ) {
    event.preventDefault()
    const card = ownDeckCards.value[randomIndex(ownDeckCards.value.length)]!
    void game.chooseInitialPouch(card.id)
    return true
  }

  const handIndex = HAND_SHORTCUT_KEYS.indexOf(key as typeof HAND_SHORTCUT_KEYS[number])
  if (handIndex >= 0 && canUseHandShortcut()) {
    const card = ownHandCards.value[handIndex]
    if (card && viewer.value !== 'observer') {
      event.preventDefault()
      game.toggleCardSelection(viewer.value, card.id)
      return true
    }
  }

  if (!canUseCommandShortcut()) return false

  const abilityIndex = ABILITY_SHORTCUT_KEYS.indexOf(key as typeof ABILITY_SHORTCUT_KEYS[number])
  if (abilityIndex >= 0) {
    const button = shortcutButton('ability', abilityIndex)
    if (button) {
      event.preventDefault()
      button.click()
      return true
    }
  }

  const actionIndex = ACTION_SHORTCUT_KEYS.indexOf(key as typeof ACTION_SHORTCUT_KEYS[number])
  if (actionIndex >= 0) {
    const button = shortcutButton('action', actionIndex)
    if (button) {
      event.preventDefault()
      button.click()
      return true
    }
  }

  return false
}

function handlePageKeydown(event: KeyboardEvent) {
  if (competitionInteractionLocked.value && event.key !== 'Escape') return
  if (
    event.metaKey
    && !event.ctrlKey
    && !event.altKey
    && !event.shiftKey
    && !event.repeat
    && event.key.toLowerCase() === 'k'
    && !targetsEditableControl(event.target)
    && onlineMetadata.value?.status === 'Active'
    && state.value.status === 'InProgress'
    && state.value.phase === 'ActiveEffects'
    && viewer.value === state.value.currentPlayer
    && !hasKeyboardBlockingLayer()
    && !game.isLoading.value
    && !game.isSubmittingCommand.value
    && !game.isQueryingPlayableActions.value
  ) {
    event.preventDefault()
    void game.advanceAutomatic()
    return
  }

  if (triggerKeyboardShortcut(event)) {
    return
  }

  if (event.key !== 'Escape') {
    return
  }

  if (eventSheetOpen.value) {
    event.preventDefault()
    closeEventSheet()
    return
  }

  if (secretStrategyDraft.value) {
    event.preventDefault()
    resetSecretStrategyDraft()
    return
  }

  if (virtualFormationCardDraft.value) {
    event.preventDefault()
    closeVirtualFormationCardDraft()
    return
  }

  if (darkSpiritMenuOpen.value) {
    event.preventDefault()
    closeDarkSpiritMenu(true)
    return
  }

  if (splendorMenuOpen.value) {
    event.preventDefault()
    closeSplendorMenu(true)
    return
  }

  if (battlefield.value?.hasOpenDetail()) {
    event.preventDefault()
    battlefield.value.closeDetail()
    return
  }

}



async function restartGame() {
  await game.resetOnlineRoom()
  // 返回房間開始新遊戲時重設回放儲存狀態。
  replaySaved.value = false
  replayError.value = ''
}

async function updateWaitingRuleModules(next: string[]) {
  await game.updateRuleModules(next)
}

async function startOnlineRoom() {
  await game.startOnlineGame(fillWithComputers.value)
}

async function leaveWaitingRoom() {
  if (await game.leaveOnlineRoom()) await router.replace('/rooms')
}

async function removeWaitingPlayer(userId: string) {
  await game.removeOnlinePlayer(userId)
}

async function dissolveWaitingRoom() {
  if (await game.dissolveOnlineRoom()) await router.replace('/rooms')
}

async function copyInviteLink() {
  const invitation = game.invitation.value
  if (!invitation) return
  const url = new URL(`/rooms/${encodeURIComponent(roomCode.value)}`, window.location.origin)
  url.searchParams.set('invite', invitation.inviteToken)
  await navigator.clipboard.writeText(url.toString())
}

async function saveCurrentReplay() {
  const sourceGameId = game.savableReplay.value?.sourceGameId
  if (!sourceGameId || replaySaved.value) return
  replaySaving.value = true
  replayError.value = ''
  try {
    await notifications.request('saveReplay', { sourceGameId })
    replaySaved.value = true
  } catch (error: unknown) {
    const code = (error as { data?: { data?: { code?: string } } }).data?.data?.code
    if (code === 'replayLibraryFull') {
      await router.push({ path: '/replays', query: { save: sourceGameId } })
    } else {
      replayError.value = presentApiError(error, '無法儲存本局')
    }
  } finally {
    replaySaving.value = false
  }
}

function returnToLobby() {
  void router.push('/rooms')
}

function applyRoomResponse(response: GameRoomResponse) {
  const ownMember = response.metadata.members.find(member => member.userId === session.userId.value)
  viewer.value = ownMember?.player ?? 'observer'
  roomCode.value = response.gameId
  notifications.dismissRoom(response.gameId)
  game.applyRoomResponse(response)
}

let roomLoadRevision = 0

async function loadRoomRoute() {
  const revision = ++roomLoadRevision
  const gameId = typeof route.params.gameId === 'string' ? route.params.gameId : ''
  resetRoomRouteState()
  routeReady.value = false
  roomRouteError.value = ''
  game.clearRoom()

  let response: GameRoomResponse
  try {
    response = await notifications.request('enter', {
      gameId, invite: typeof route.query.invite === 'string' ? route.query.invite : undefined,
    })
  } catch (error) {
    if (revision === roomLoadRevision) {
      roomRouteError.value = roomRouteResult(error)
      routeReady.value = true
    }
    return
  }

  if (revision !== roomLoadRevision) return
  if (response.metadata.status === 'Dissolved') {
    roomRouteError.value = '找不到這個房間'
  } else {
    applyRoomResponse(response)
    if (route.query.invite) await router.replace(`/rooms/${encodeURIComponent(response.gameId)}`)
  }
  if (revision === roomLoadRevision) routeReady.value = true
}

onMounted(() => {
  void rulesCatalog.load().catch(() => undefined)
  window.addEventListener('click', handlePageClick)
  window.addEventListener('keydown', handlePageKeydown)
  watch(() => [route.params.gameId, route.query.invite], () => { void loadRoomRoute() }, { immediate: true })
})

onBeforeUnmount(() => {
  window.removeEventListener('click', handlePageClick)
  window.removeEventListener('keydown', handlePageKeydown)
  roomLoadRevision += 1
  clearTimeout(setupRevealTimer)
  game.clearRoom()
})

watch(
  () => notifications.visibleNotifications.value,
  (items) => {
    const removal = items.find(notification => notification.gameId === roomCode.value && (notification.kind === 'removed' || notification.kind === 'dissolved'))
    if (!removal) return
    game.clearRoom()
    void router.replace('/rooms')
  },
  { deep: true },
)

watch(
  () => onlineMetadata.value?.status,
  (status, previous) => {
    if (status === 'Waiting') {
      closeEventSheet()
      detailsOpen.value = false
    }
    if (status !== 'Active' || previous === 'Active') return
    clearTimeout(setupRevealTimer)
    showSetupReveal.value = true
    setupRevealTimer = setTimeout(() => { showSetupReveal.value = false }, 1800)
  },
)
watch(() => game.roomDissolved.value, dissolved => { if (dissolved) void router.replace('/rooms') })
watch(() => battleRecordContentRevision(battleRecordGroups.value), (revision, previous = revision) => {
  if (revision === previous) return
  void nextTick(() => {
    scrollBattleRecordToLatest(desktopEventFeed.value)
    if (eventSheetOpen.value) scrollEventSheetToBottom()
  })
})

function starLabel(star: import('~/types/fewfc').StarKind): string {
  return {
    Metal: '金星‧太白',
    Wood: '木星‧歲星',
    Water: '水星‧辰星',
    Fire: '火星‧熒惑',
    Earth: '土星‧鎮星',
  }[star]
}

function strategyLabel(strategy: SecretStrategy): string {
  return {
    GoldenCicada: '金蟬',
    StealTheBeam: '偷梁',
    MuddyWaters: '混水',
    WatchTheFire: '觀火',
    LureTheTigerAway: '離山',
    ReturnSoul: '還魂',
    SheepStealing: '牽羊',
    DarkCrossing: '暗渡',
    DeceiveHeaven: '瞞天',
    Retreat: '走為',
  }[strategy]
}

function teamLabel(team: TeamId): string {
  if (team === 'team-a') return 'A 隊'
  if (team === 'team-b') return 'B 隊'

  const player = state.value.players.find((candidate) => candidate.team === team)
  return player ? playerLabel(player.id) : team
}

function memberForPlayer(player: PlayerId): GameRoomMember | undefined {
  return onlineMetadata.value?.members.find((member) => member.player === player)
}

function playerLabel(value: PlayerId | null): string {
  if (!value) return '準備開始'
  return displayNames.value[value] ?? value
}

function previewComputerSeat(player: PlayerId): boolean {
  return ordinaryRoomMode.value && isRoomOwner.value && fillWithComputers.value && !memberForPlayer(player)
}

function teamMembers(team: TeamId): string[] {
  return state.value.players
    .filter((player) => player.team === team)
    .map((player) => playerLabel(player.id))
}

function waitingMemberStatus(member: GameRoomMember | undefined): string {
  return competitionWaitingMemberStatus(member, competitionRoomMode.value)
}

function playableActionName(action: PlayableAction): string {
  if (action.type === 'pass') {
    return '跳過'
  }
  if (action.type === 'retrievePreviousTurnDiscard') {
    return '棄牌回收'
  }
  if (action.type === 'triggerSecretStrategy') {
    return `秘計‧${strategyLabel(secretStrategyOptionStrategy(action.option))}`
  }
  if (action.type === 'changeProfession') {
    return `轉職：${action.name}`
  }
  if (action.type !== 'performFormation') {
    return action.name
  }
  if (action.matchOption) {
    return `${action.name}（${action.matchOption.preview ?? `指定牌 ${action.matchOption.card}`}）`
  }
  if (!action.starSubstitution) {
    return action.name
  }

  const substitution = action.starSubstitution
  const card = state.value.hands
    .flatMap(hand => hand.cards.kind === 'known' ? hand.cards.cards : [])
    .find(candidate => candidate.id === substitution.card)
  const cardLabel = card?.label ?? `牌 ${substitution.card}`

  return `${action.name}（${cardLabel}：${cardElementLabel(substitution.printedElement)}視為${cardElementLabel(substitution.interpretedElement)}）`
}

function cardElementLabel(element: Element): string {
  return `${environmentLabel(element).replace('環境', '')}牌`
}

function playableAbilityKey(
  ability: Extract<PlayableAction, { type: 'activateProfessionAbility' | 'useSpiritSkill' }>,
): string {
  if (ability.type === 'useSpiritSkill') {
    return `spirit:${ability.id}:${ability.selectedCard ?? ''}:${ability.declaredLevel ?? ''}`
  }
  return `profession:${ability.id}:${ability.cards.join('-')}:${ability.targetCard ?? ''}:${ability.declaredElement ?? ''}:${ability.declaredLevel ?? ''}:${ability.inputRequirement?.type ?? ''}`
}

function knownCardLabel(cardId: number): string {
  const card = state.value.hands
    .flatMap(hand => hand.cards.kind === 'known' ? hand.cards.cards : [])
    .find(candidate => candidate.id === cardId)
  return card?.label ?? `牌 ${cardId}`
}

function playableActionDetail(action: PlayableAction): string {
  return presentPlayableAction(action)
}

function playableActionIdentity(action: PlayableAction): string {
  const parts: string[] = []
  if (action.type === 'activateProfessionAbility') {
    if (action.cards.length) parts.push(`所選牌：${action.cards.map(knownCardLabel).join('、')}`)
    if (action.targetCard !== null) parts.push(`指定牌：${knownCardLabel(action.targetCard)}`)
    if (action.declaredElement !== null) parts.push(`宣告屬性：${cardElementLabel(action.declaredElement)}`)
    if (action.declaredLevel !== null) parts.push(`宣告等級：${action.declaredLevel}`)
  } else if (action.type === 'useSpiritSkill') {
    if (action.selectedCard !== null) parts.push(`指定牌：${knownCardLabel(action.selectedCard)}`)
    if (action.declaredLevel !== null) parts.push(`宣告等級：${action.declaredLevel}`)
  }
  return parts.length ? `${playableActionName(action)}；${parts.join('；')}` : playableActionName(action)
}

function phaseLabel(value: string): string {
  const labels: Record<string, string> = {
    ActiveEffects: '效果處理',
    Action: '行動',
    MainPhase: '主要階段',
    TurnStart: '回合開始',
    TurnDraw: '回合抽牌',
    TurnEnd: '回合結束',
  }
  return labels[value] ?? value
}

function environmentLabel(value: PublicGameState['environment']): string {
  if (!value) return '無環境'
  return {
    Metal: '金行',
    Wood: '木行',
    Water: '水行',
    Fire: '火行',
    Earth: '土行',
  }[value]
}

function pendingChoiceLabel(choice: PublicGameState['pendingChoice']): string {
  if (!choice) return '等待選擇'
  return pendingDrawStatus(choice) ?? presentPendingChoice(choice.reason)
}

function formationChoiceLabel(formationId: string): string {
  const labels: Record<string, string> = {
    'echo:ringing-metal': '商調‧鳴金',
    'echo:falling-wood': '角調‧落木',
    'echo:flowing-water': '羽調‧流水',
    'echo:war-fire': '徵調‧戰火',
    'echo:split-earth': '宮調‧裂土',
    'echo:pure-fire': '變徵‧淨火',
    'echo:plant-earth': '變宮‧植土',
  }
  return labels[formationId] ?? formationId
}

</script>

<style>
@reference "../../assets/css/main.css";

@scope (.game-page) {
:scope { @apply flex min-h-0 flex-1 flex-col overflow-hidden; }
.back-button { @apply grid size-9 place-items-center border border-[var(--app-border-strong)] bg-[rgba(17,23,19,.88)] text-base text-[var(--app-text)] hover:border-[var(--app-accent)] hover:text-gold-light; }
.battlefield-back { @apply pointer-events-auto absolute top-4 left-4; }
.battle-layout { @apply relative grid min-h-0 flex-1; grid-template-columns: minmax(0, 1fr) clamp(260px, 25vw, 360px); gap: 10px; padding: 10px; }
.battlefield-nav { @apply pointer-events-none absolute z-[46]; inset: 10px calc(clamp(260px, 25vw, 360px) + 20px) 10px 10px; }
.battlefield-nav > * { pointer-events: auto; }
.mobile-event-summary, .selection-count { @apply hidden; }
.action-candidates p { color: var(--battle-text-secondary); font-size: 12px; }
.spirit-level-picker { @apply relative; }
.spirit-level-trigger { @apply grid min-h-8 min-w-12 place-items-center border border-[var(--app-border-strong)] bg-[var(--app-surface-raised)] px-2.5 py-1.5 text-[10px] text-[var(--app-text)] hover:border-[var(--app-accent)]; }
.spirit-level-trigger:focus-visible { outline: 2px solid #d1ad62; outline-offset: 2px; }
.spirit-level-picker .splendor-level-trigger { border-color: rgba(232,140,93,.62); border-radius: 10px; background: radial-gradient(ellipse at 12% 0%, rgba(232,140,93,.25), transparent 72%), linear-gradient(140deg, rgba(239,255,246,.13), transparent 62%), color-mix(in srgb, var(--app-surface-raised) 78%, transparent); color: #ffc091; box-shadow: inset 0 1px rgba(255,255,255,.2), 0 0 14px rgba(232,140,93,.1); }
.spirit-level-picker .splendor-level-trigger:hover, .spirit-level-picker .splendor-level-trigger:focus-visible { border-color: #f3a16f; background: radial-gradient(ellipse at 12% 0%, rgba(232,140,93,.36), transparent 72%), rgba(255,255,255,.12); color: #ffd0aa; box-shadow: inset 0 1px rgba(255,255,255,.28), 0 0 18px rgba(232,140,93,.2); }
.spirit-level-options { @apply absolute bottom-[calc(100%+5px)] left-1/2 z-10 grid min-w-20 -translate-x-1/2 gap-1 border border-[var(--app-accent)] bg-[var(--app-surface-muted)] p-1 shadow-[0_10px_24px_rgba(0,0,0,.45)]; }
.action-candidates .spirit-level-options button { @apply min-h-7 whitespace-nowrap px-2 py-1; }
.action-candidates .skip-action { @apply border-[var(--app-accent)] text-gold-light; }
.action-processing { @apply rounded-full px-3 py-1 text-center text-[10px]; color: #f0d18a; background: rgba(119,89,30,.3); }
.action-error { @apply text-[#d79587]; }
.action-prompt { @apply text-[var(--app-text-muted)]; }
.room-waiting-status { @apply flex flex-none flex-wrap items-baseline justify-center gap-x-3 border-b border-[var(--app-border)] bg-[var(--app-surface-raised)] px-3 py-1.5 text-center text-xs text-[var(--app-text-muted)]; overflow-wrap: anywhere; }
.room-waiting-status strong { color: var(--app-text); }
.virtual-formation-card-dialog { @apply max-w-[min(560px,calc(100vw-32px))]; }
.virtual-formation-card-matrix { @apply mx-auto border-collapse text-xs; }
.virtual-formation-card-matrix th { @apply border border-[var(--app-border-strong)] bg-[var(--app-surface-raised)] px-2 py-1.5 font-normal text-muted; }
.virtual-formation-card-matrix tbody th { @apply min-w-14 text-gold-light; }
.virtual-formation-card-matrix td { @apply border border-[var(--app-border-strong)] p-0; }
.virtual-formation-card-option { @apply grid size-11 place-items-center bg-[var(--app-surface-subtle)] font-serif text-sm text-[#e5dfd1] hover:bg-[#3a443d] hover:text-gold-light disabled:cursor-not-allowed disabled:opacity-45; }
.virtual-formation-card-option:focus-visible { @apply relative z-1 outline-2 outline-offset-[-3px] outline-[#d1ad62]; }
.virtual-formation-card-cancel { @apply mt-5 min-h-9 border border-[var(--app-border-strong)] bg-[var(--app-surface-raised)] px-4 py-2 text-xs text-[var(--app-text)] hover:border-[var(--app-accent)] hover:text-gold-light; }
.choice-cards { @apply flex max-w-[min(620px,calc(100vw-48px))] flex-wrap justify-center gap-2; }
.choice-cards .choice-card { width: clamp(76px, 11vw, 112px); }
.choice-options { @apply mt-3 flex max-w-[min(620px,calc(100vw-48px))] flex-wrap justify-center gap-2; }
.choice-options button { @apply min-h-10 border border-[var(--app-border-strong)] bg-[var(--app-surface-raised)] px-3 py-2 text-xs text-[var(--app-text)] hover:border-[var(--app-accent)] hover:text-gold-light disabled:cursor-not-allowed disabled:opacity-45; }
.choice-options button:focus-visible { @apply border-[#d1ad62] outline-2 outline-offset-2 outline-[#d1ad62]; }
.choice-options button.selected,
.choice-options button[aria-pressed="true"] { @apply font-bold; border-color: var(--app-accent); background: var(--app-accent); color: var(--app-on-accent); box-shadow: 0 0 0 2px var(--app-accent-soft); }
.choice-actions { @apply mt-5; }
.choice-actions .choice-confirm { @apply border-[var(--app-accent)] bg-[var(--app-accent)] font-bold hover:bg-[var(--app-accent-strong)]; color: var(--app-on-accent); }
.choice-count { @apply mt-4 text-xs text-muted; }
.choice-submit { @apply mt-3 border border-[var(--app-accent)] bg-[var(--app-accent)] px-5 py-2 text-xs font-bold disabled:cursor-not-allowed disabled:opacity-45; color: var(--app-on-accent); }
.setup-reveal { @apply absolute inset-0 z-15 grid place-items-center bg-[var(--app-overlay)] text-center backdrop-blur-[5px]; }
.setup-reveal > div { @apply grid w-[min(520px,calc(100vw-32px))] gap-4 border border-[var(--app-accent)] bg-[var(--app-surface-raised)] p-7; }
.setup-reveal h2 { @apply font-serif text-2xl text-gold-light; }
.setup-reveal ol { @apply m-0 grid list-none grid-cols-4 gap-2 p-0 max-[600px]:grid-cols-2; counter-reset: order; }
.setup-reveal li { @apply border border-[var(--app-border)] bg-[var(--app-surface-muted)] p-2 text-xs; counter-increment: order; }
.setup-reveal li::before { content: counter(order) ". "; color: #c6a35e; }
.revealed-teams { @apply grid grid-cols-2 gap-3; }
.revealed-teams span { @apply grid gap-1 border border-[var(--app-border)] p-3 text-xs text-muted; }
.revealed-teams strong { @apply text-gold-light; }
.observer-leave { @apply absolute top-3 right-3; }
.invite-link { @apply justify-self-start border-0 bg-transparent text-xs text-gold-light; }

.game-sidebar { @apply grid min-h-0 grid-rows-[minmax(0,1fr)] overflow-hidden; }
.panel-title { @apply flex items-start justify-between; }
.event-panel { @apply relative min-h-0 overflow-auto rounded-[24px] p-5; }
.panel-title h2 { @apply font-serif text-[15px]; }
@media (min-width: 901px) {
  .panel-title h2 { font-size: 17px; }
}

@media (max-width: 900px) {
  .battle-layout { @apply grid-cols-1 grid-rows-[minmax(0,1fr)_auto] overflow-hidden; gap: 0; padding: 0; }
  .battlefield-nav { inset: 0; }
  .game-sidebar { @apply hidden; }
  .mobile-event-summary { @apply flex min-w-0 items-center gap-2 border-0 px-3 py-2 text-left; background: linear-gradient(135deg, rgba(239,255,246,.14), transparent 60%), color-mix(in srgb, var(--app-surface-raised) 70%, transparent); box-shadow: 0 -8px 22px rgba(0,0,0,.18); -webkit-backdrop-filter: blur(20px) saturate(1.24); backdrop-filter: blur(20px) saturate(1.24); }
  .mobile-event-summary strong { @apply shrink-0 font-serif text-[11px] text-gold-light; }
  .mobile-event-summary .record-preview { @apply min-w-0 flex-1 truncate text-[12px] text-muted; }
  .record-preview b { color: var(--app-text); }
  .record-preview span::before { content: ' · '; }
  .mobile-event-summary svg { flex: none; color: var(--app-text); }
  .record-hp-changes { display: grid; gap: 1px; font-size: 12px; color: var(--app-danger); }
  .record-hp-changes .healed { color: var(--app-success); }
}

@media (max-width: 600px) {
  .battlefield-back { top: 10px; left: 10px; }
  :scope[data-in-game="false"] .battlefield-back { width: 44px; height: 44px; border-radius: 50%; color: #f1ecdc; }
}
@media (max-width: 600px) and (orientation: portrait) {
  :scope[data-in-game="true"] .battlefield-back {
    top: 5px;
    left: 7px;
    width: 44px;
    height: 44px;
    border: 0;
    border-radius: 50%;
    color: #fff8e4;
    background: rgba(12,31,28,.82);
  }
  :scope[data-in-game="true"] > :is(.room-operation-clock,.competition-clock,.room-waiting-status,.form-error) {
    min-height: 54px;
    padding-right: 56px;
  }
  .observer-leave { top: auto; bottom: 2px; right: 6px; min-height: 44px; padding: 0 10px; }
  .battle-layout:has(.observer-leave) { grid-template-rows: minmax(0, 1fr) 48px; }
  .battle-layout:has(.observer-leave) .mobile-event-summary { margin-right: 84px; }
  .mobile-event-summary {
    min-height: 48px;
    padding: 6px 12px;
    gap: 10px;
    background: var(--app-surface-raised);
    border-top: 1px solid var(--app-border);
    box-shadow: none;
  }
  .mobile-event-summary strong { font-size: 14px; }
  .mobile-event-summary .record-preview { display: grid; gap: 1px; font-size: 12px; line-height: 1.4; color: color-mix(in srgb, var(--app-text) 78%, var(--app-surface)); }
  .record-preview b { font-size: 13px; }
  .record-preview > * { overflow: hidden; text-overflow: ellipsis; }
  .record-preview span::before { content: none; }
  .selection-count { display: inline; white-space: nowrap; color: var(--app-accent-strong); }
  .action-prompt { font-size: 13px; color: var(--battle-text-secondary); }
}
}

.event-sheet-portal {
  @apply fixed inset-0 z-50;
}
.event-sheet-portal .event-sheet-backdrop { @apply absolute inset-0 size-full cursor-default border-0 bg-[var(--app-overlay)] p-0 backdrop-blur-[5px]; }
.event-sheet-portal .event-sheet { @apply fixed right-0 bottom-0 left-0 z-1 grid max-h-[72dvh] grid-rows-[auto_auto_minmax(0,1fr)] overflow-hidden rounded-t-2xl border-x-0 border-b-0 border-t text-[var(--app-text)]; border-color: rgba(245,253,247,.28); border-radius: 20px 20px 0 0; background: radial-gradient(ellipse at 90% 100%, rgba(114,172,137,.14), transparent 58%), linear-gradient(140deg, rgba(239,255,246,.18), rgba(122,174,143,.035) 45%, transparent 76%), color-mix(in srgb, var(--app-surface-raised) 78%, transparent); box-shadow: inset 0 1px rgba(255,255,255,.27), 0 -18px 48px rgba(0,0,0,.4); -webkit-backdrop-filter: blur(22px) saturate(1.3); backdrop-filter: blur(22px) saturate(1.3); }
.event-sheet-portal .event-sheet > header { @apply flex items-center justify-between border-b border-line px-4 py-3; }
.event-sheet-portal .event-sheet h2 { @apply font-serif text-base text-gold-light; }
.event-sheet-portal .event-sheet header button { @apply grid size-8 place-items-center border border-[var(--app-border-strong)] bg-transparent text-xl text-muted; }
.event-sheet-portal .event-sheet-feed { @apply min-h-0 overflow-y-auto p-4; overscroll-behavior: contain; }
.event-sheet-portal .new-event-button { @apply mx-auto mt-2 border border-[var(--app-accent)] bg-[var(--app-surface-muted)] px-3 py-1.5 text-[10px] text-gold-light; }

@media (max-width: 600px) and (orientation: portrait) {
  .event-sheet-portal .event-sheet header button { width: 44px; height: 44px; border-radius: 50%; }
  .event-sheet-portal .event-sheet { background: var(--app-surface-raised); }
}

/* 說明浮在操作區外，不改變按鈕位置，也不攔截指標。 */
.anchored-surface.action-detail {
  width: max-content;
  max-width: min(26rem, 100vw - 24px);
  padding: 9px 13px;
  border: 1px solid var(--app-border-strong);
  border-radius: 12px;
  background: var(--app-surface-raised);
  color: var(--app-text);
  box-shadow: var(--app-shadow-md);
  pointer-events: none;
  overflow-wrap: anywhere;
  text-align: left;
}

/* Teleport 後的選單已不再位於 action-dock，仍沿用原本的視覺樣式。 */
.anchored-surface.spirit-level-options { @apply grid min-w-20 gap-1 p-1; border: 1px solid color-mix(in srgb, var(--app-border-strong) 82%, transparent); border-radius: 12px; background: linear-gradient(140deg, color-mix(in srgb, var(--app-text) 9%, transparent), transparent 64%), color-mix(in srgb, var(--app-surface-muted) 88%, transparent); box-shadow: inset 0 1px color-mix(in srgb, var(--app-text) 12%, transparent), var(--app-shadow-md); -webkit-backdrop-filter: blur(18px) saturate(1.25); backdrop-filter: blur(18px) saturate(1.25); }
.anchored-surface.spirit-level-options button { @apply min-h-7 whitespace-nowrap px-2 py-1 text-[10px] text-[var(--app-text)]; border: 1px solid rgba(245,253,247,.18); border-radius: 8px; background: rgba(237,255,244,.07); transition: background .16s ease, border-color .16s ease, color .16s ease; }
.anchored-surface.spirit-level-options button:hover, .anchored-surface.spirit-level-options button:focus-visible { border-color: rgba(226,196,111,.8); background: rgba(255,255,255,.13); outline-color: #d1ad62; }
.anchored-surface.spirit-level-options.splendor-level-options { border-color: rgba(232,140,93,.62); background: radial-gradient(ellipse at 12% 0%, rgba(232,140,93,.2), transparent 70%), linear-gradient(140deg, rgba(239,255,246,.15), transparent 64%), color-mix(in srgb, #142820 84%, transparent); box-shadow: inset 0 1px rgba(255,255,255,.22), 0 0 18px rgba(232,140,93,.12), 0 10px 24px rgba(0,0,0,.38); }
.anchored-surface.spirit-level-options.splendor-level-options button:hover, .anchored-surface.spirit-level-options.splendor-level-options button:focus-visible { border-color: #f3a16f; background: rgba(232,140,93,.18); color: #ffd0aa; outline-color: #f3a16f; }
.modal-shell.choice-overlay { @apply fixed inset-0 z-[70] grid place-items-center p-4 text-center; background: transparent; }
.modal-shell.choice-overlay > .modal-shell-backdrop { background: var(--app-choice-overlay); backdrop-filter: blur(5px); }
.modal-shell.choice-overlay > .choice-overlay-panel { @apply relative z-1 max-h-[calc(100dvh-32px)] w-full max-w-[560px] text-[var(--app-text)]; border: 1px solid rgba(245,253,247,.28); border-radius: 20px; background: radial-gradient(ellipse at 90% 100%, rgba(114,172,137,.12), transparent 58%), linear-gradient(140deg, rgba(239,255,246,.19), rgba(122,174,143,.035) 45%, transparent 76%), color-mix(in srgb, var(--app-surface-raised) 78%, transparent); box-shadow: inset 0 1px rgba(255,255,255,.28), var(--app-shadow-lg); -webkit-backdrop-filter: blur(24px) saturate(1.32); backdrop-filter: blur(24px) saturate(1.32); }
.modal-shell.choice-overlay .modal-shell-toolbar { @apply px-3 pt-3; }
.modal-shell.choice-overlay .modal-shell-content { padding: 4px clamp(12px, 4vw, 30px) 24px; }
.modal-shell.choice-overlay.modal-shell--minimized { place-items: end; padding-bottom: max(16px, env(safe-area-inset-bottom)); }
.modal-shell.choice-overlay.modal-shell--minimized > .choice-overlay-panel { @apply w-auto border-0 p-1 shadow-none backdrop-filter-none; background: transparent; }
.modal-shell.choice-overlay.modal-shell--minimized .modal-shell-toolbar { @apply p-0; }
.modal-shell.choice-overlay.modal-shell--minimized .modal-shell-size-toggle { box-shadow: var(--app-shadow-md); }
.modal-shell.choice-overlay > .modal-shell-panel.choice-overlay-panel h2 { @apply mt-2.5 mb-5 font-serif; }
.modal-shell.choice-overlay .choice-selection-summary { @apply mx-auto mb-1 flex max-w-[390px] items-center justify-between gap-3 text-xs text-gold-light; }
.modal-shell.choice-overlay .choice-selection-summary button { @apply border px-2 py-1 text-[10px] text-[var(--app-text)]; border-color: rgba(245,253,247,.25); border-radius: 8px; background: rgba(237,255,244,.08); }
.modal-shell.choice-overlay .choice-selection-summary button:hover { border-color: rgba(226,196,111,.8); background: rgba(255,255,255,.13); }
.modal-shell.choice-overlay .action-detail { @apply pointer-events-none sticky bottom-0 z-8 p-3 text-left text-xs leading-5 text-muted; border: 1px solid rgba(245,253,247,.24); border-radius: 12px; background: linear-gradient(135deg, rgba(239,255,246,.14), transparent 65%), rgba(20,40,32,.92); box-shadow: 0 12px 28px rgba(0,0,0,.4); -webkit-backdrop-filter: blur(16px); backdrop-filter: blur(16px); }
.modal-shell.choice-overlay .action-detail strong { @apply mr-2 text-gold-light; }
.modal-shell.choice-overlay .virtual-formation-card-dialog { @apply max-w-[min(560px,calc(100vw-32px))]; }
.modal-shell.choice-overlay .virtual-formation-card-matrix { @apply mx-auto border-collapse text-xs; }
.modal-shell.choice-overlay .virtual-formation-card-matrix th { @apply border border-[var(--app-border-strong)] bg-[var(--app-surface-raised)] px-2 py-1.5 font-normal text-muted; }
.modal-shell.choice-overlay .virtual-formation-card-matrix tbody th { @apply min-w-14 text-gold-light; }
.modal-shell.choice-overlay .virtual-formation-card-matrix td { @apply border border-[var(--app-border-strong)] p-0; }
.modal-shell.choice-overlay .virtual-formation-card-option { @apply grid size-11 place-items-center bg-[var(--app-surface-subtle)] font-serif text-sm text-[#e5dfd1] hover:bg-[#3a443d] hover:text-gold-light disabled:cursor-not-allowed disabled:opacity-45; }
.modal-shell.choice-overlay .virtual-formation-card-option:focus-visible { @apply relative z-1 outline-2 outline-offset-[-3px] outline-[#d1ad62]; }
.modal-shell.choice-overlay .virtual-formation-card-cancel { @apply mt-5 min-h-9 border border-[var(--app-border-strong)] bg-[var(--app-surface-raised)] px-4 py-2 text-xs text-[var(--app-text)] hover:border-[var(--app-accent)] hover:text-gold-light; }
.modal-shell.choice-overlay .choice-cards { @apply flex max-w-[min(620px,calc(100vw-48px))] flex-wrap justify-center gap-2; }
.modal-shell.choice-overlay .choice-cards .choice-card { width: clamp(76px, 11vw, 112px); }
.modal-shell.choice-overlay .choice-options { @apply mt-3 flex max-w-[min(620px,calc(100vw-48px))] flex-wrap justify-center gap-2; }
.modal-shell.choice-overlay .choice-options button { @apply min-h-10 border px-3 py-2 text-xs text-[var(--app-text)] disabled:cursor-not-allowed disabled:opacity-45; border-color: rgba(245,253,247,.23); border-radius: 10px; background: linear-gradient(135deg, rgba(239,255,246,.13), transparent 64%), rgba(237,255,244,.07); box-shadow: inset 0 1px rgba(255,255,255,.14); transition: background .16s ease, border-color .16s ease; }
.modal-shell.choice-overlay .choice-options button:hover:not(:disabled) { border-color: rgba(226,196,111,.78); background-color: rgba(255,255,255,.13); color: #f4d78b; }
.modal-shell.choice-overlay .choice-options button:focus-visible { @apply border-[#d1ad62] outline-2 outline-offset-2 outline-[#d1ad62]; }
.modal-shell.choice-overlay .choice-options button.selected, .modal-shell.choice-overlay .choice-options button[aria-pressed="true"] { @apply font-bold; border-color: var(--app-accent); background: var(--app-accent); color: var(--app-on-accent); box-shadow: 0 0 0 2px var(--app-accent-soft); }
.modal-shell.choice-overlay .choice-actions { @apply mt-5; }
.modal-shell.choice-overlay .choice-actions .choice-confirm { @apply border-[var(--app-accent)] bg-[var(--app-accent)] font-bold hover:bg-[var(--app-accent-strong)]; color: var(--app-on-accent); }
.modal-shell.choice-overlay .choice-count { @apply mt-4 text-xs text-muted; }
.modal-shell.choice-overlay .choice-submit { @apply mt-3 border border-[var(--app-accent)] bg-[var(--app-accent)] px-5 py-2 text-xs font-bold disabled:cursor-not-allowed disabled:opacity-45; color: var(--app-on-accent); }
</style>
