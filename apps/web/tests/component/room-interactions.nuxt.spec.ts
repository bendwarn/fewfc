import { mountSuspended } from '@nuxt/test-utils/runtime'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h } from 'vue'
import { useBattleActionHint } from '~/composables/useBattleActionHint'
import CardChoiceMatrix from '~/components/CardChoiceMatrix.vue'
import ChainChoice from '~/components/ChainChoice.vue'
import DiscardPileControl from '~/components/DiscardPileControl.vue'
import GameCard from '~/components/GameCard.vue'
import SplitEarthFormationChoice from '~/components/SplitEarthFormationChoice.vue'
import ThemeSelector from '~/components/ThemeSelector.vue'

const cards = [
  { id: 11, label: '金 2 級', element: 'Metal' as const, level: 2, secretStrategies: [] },
  { id: 12, label: '火 4 級', element: 'Fire' as const, level: 4, secretStrategies: [] },
]

afterEach(() => {
  document.querySelectorAll('.game-card-preview-layer').forEach(element => element.remove())
  localStorage.clear()
  delete document.documentElement.dataset.theme
  document.documentElement.style.colorScheme = ''
  vi.useRealTimers()
})

describe('ThemeSelector', () => {
  it('persists explicit preference and follows system changes in system mode', async () => {
    let systemListener: ((event: MediaQueryListEvent) => void) | undefined
    const media = {
      matches: true,
      addEventListener: (_event: string, listener: (event: MediaQueryListEvent) => void) => {
        systemListener = listener
      },
      removeEventListener: vi.fn(),
    }
    vi.stubGlobal('matchMedia', vi.fn(() => media))

    const wrapper = await mountSuspended(ThemeSelector)
    await wrapper.get('[aria-label^="外觀："]').trigger('click')
    await wrapper.findAll('[role="menuitemradio"]').find(option => option.text().includes('亮色'))!.trigger('click')
    expect(document.documentElement.dataset.theme).toBe('light')
    expect(localStorage.getItem('fewfc-color-theme')).toBe('light')

    await wrapper.get('[aria-label^="外觀："]').trigger('click')
    await wrapper.findAll('[role="menuitemradio"]').find(option => option.text().includes('系統'))!.trigger('click')
    expect(document.documentElement.dataset.theme).toBeUndefined()
    expect(document.documentElement.style.colorScheme).toBe('dark')

    systemListener?.({ matches: false } as MediaQueryListEvent)
    await wrapper.vm.$nextTick()
    expect(document.documentElement.style.colorScheme).toBe('light')
  })
})

describe('useBattleActionHint', () => {
  it('長按看說明後放開不送出行動，下一次輕點正常發動', async () => {
    vi.useFakeTimers()
    const execute = vi.fn()
    const wrapper = await mountSuspended(defineComponent({
      setup() {
        const { actionDetail, actionHint } = useBattleActionHint()
        return () => h('button', { ...actionHint('進行五行攻擊'), onClick: execute }, actionDetail.value?.text ?? '攻擊')
      },
    }), { attachTo: document.body })
    const button = wrapper.get('button')
    await button.trigger('pointerdown', { pointerType: 'touch' })
    await vi.advanceTimersByTimeAsync(450)
    expect(button.text()).toBe('進行五行攻擊')
    await button.trigger('pointerup')
    await button.trigger('pointerleave')
    await button.trigger('click', { detail: 1 })
    expect(execute).not.toHaveBeenCalled()
    expect(button.text()).toBe('攻擊')
    await button.trigger('pointerdown', { pointerType: 'touch' })
    await button.trigger('pointerup')
    await button.trigger('click', { detail: 1 })
    expect(execute).toHaveBeenCalledOnce()
    wrapper.unmount()
  })
})

describe('DiscardPileControl', () => {
  it('手機疊牌分開呈現上回合牌面與目前棄牌張數，空牌堆仍可讀取牌庫數量', async () => {
    const wrapper = await mountSuspended(DiscardPileControl, {
      props: { compact: true, owner: null, count: 12, deckCount: 24, featuredCard: cards[0], open: false, unavailable: false },
    })
    const trigger = wrapper.get('button')
    expect(wrapper.get('.discard-ribbon').text()).toBe('棄牌 12')
    expect(trigger.attributes('aria-label')).toBe('查看共用棄牌詳情。目前棄牌 12 張，牌庫 24 張。上回合棄牌：金 2 級')
    await trigger.trigger('click')
    expect(wrapper.emitted('toggle')).toHaveLength(1)

    await wrapper.setProps({ count: 0, featuredCard: null, unavailable: true })
    expect(wrapper.find('.featured-discard-card').exists()).toBe(false)
    expect(wrapper.get('.discard-ribbon').text()).toBe('棄牌 0')
    expect(wrapper.get('.discard-deck-count').text()).toContain('24')
    expect(trigger.attributes('aria-label')).toBe('查看共用棄牌詳情。目前棄牌 0 張，牌庫 24 張')
    expect(trigger.attributes('disabled')).toBeDefined()
  })
})

describe('GameCard', () => {
  it('只在直向手牌顯示五行角標，切換版面保留選取且不揭露暗牌', async () => {
    const wrapper = await mountSuspended(GameCard, {
      props: { card: cards[0], selectable: true, selected: true, handLayout: 'portrait' },
    })
    expect(wrapper.get('.card-index').text()).toBe('金 2')
    expect(wrapper.get('.game-card-selected').text()).toBe('✓')
    await wrapper.setProps({ handLayout: 'standard' })
    expect(wrapper.find('.card-index').exists()).toBe(false)
    expect(wrapper.get('button').attributes('aria-pressed')).toBe('true')
    await wrapper.setProps({ handLayout: 'portrait', hidden: true, selected: false, handPreview: { handTop: 440 } })
    expect(wrapper.find('.card-index').exists()).toBe(false)
    expect(wrapper.get('button').attributes('aria-label')).toBe('牌背')
    expect(wrapper.text()).not.toContain('金')
    const preview = document.querySelector('.game-card-preview')!
    expect(preview.querySelector('img')?.getAttribute('src')).toBe('/cards/back.webp')
    expect(preview.textContent).not.toContain('金')
    wrapper.unmount()
  })

  it('previews after a long press without selecting, then still selects on a later click', async () => {
    vi.useFakeTimers()
    const wrapper = await mountSuspended(GameCard, {
      attachTo: document.body,
      props: { card: cards[0], selectable: true },
    })

    await wrapper.get('button').trigger('pointerdown', { button: 0 })
    await vi.advanceTimersByTimeAsync(480)
    expect(document.querySelector('.game-card-preview-layer')).not.toBeNull()

    await wrapper.get('button').trigger('pointerup', { button: 0 })
    await wrapper.get('button').trigger('click')
    expect(wrapper.emitted('select')).toBeUndefined()

    await wrapper.get('button').trigger('click')
    expect(wrapper.emitted('select')).toStrictEqual([[]])
  })
})

describe('CardChoiceMatrix', () => {
  it('announces the cell and emits the precise selected card id', async () => {
    const wrapper = await mountSuspended(CardChoiceMatrix, {
      props: {
        cards,
        label: '商調‧鳴金牌組矩陣',
        caption: '從牌組選擇一張牌',
        actionLabel: '選擇牌',
      },
    })

    const metalTwo = wrapper.get('[aria-label="選擇牌：金 2 級，共 1 張，已選 0 張"]')
    expect(wrapper.get('[role="group"]').attributes('aria-label')).toBe('商調‧鳴金牌組矩陣')
    await metalTwo.trigger('click')
    expect(wrapper.emitted('choose')).toStrictEqual([[11]])
  })
})

describe('ChainChoice', () => {
  const chainProps = {
    pouchOwners: ['p1'],
    pouchOwner: 'p1',
    pouchCards: cards,
    pouchCard: cards[0],
    triggerCards: [cards[1]],
    triggerCard: cards[1],
    strategyOptions: [],
    selectedStrategy: null,
    selectedStrategyAction: null,
    selectedTarget: null,
    selectedStar: null,
    breakStar: false,
    selectedRetreatCard: null,
    handCards: [],
    playerLabel: (player: string) => ({ p1: '甲', p2: '乙' })[player] ?? player,
    strategyLabel: (strategy: string) => strategy,
    starLabel: (star: string) => star,
  }

  it('summarizes the sole pouch recipient before the cards when no local recipient draft exists', async () => {
    const wrapper = await mountSuspended(ChainChoice, {
      props: {
        ...chainProps,
        pouchOwner: null,
      },
    })

    expect(wrapper.find('.choice-selection-summary').text()).toContain('錦囊給予：甲')
    expect(wrapper.find('[aria-label="選擇錦囊持有者"]').exists()).toBe(false)
    expect(wrapper.findAll("h3").map((heading) => heading.text())).toEqual([
      "給予對象",
      "選擇錦囊牌",
      "選擇觸發牌（可選）",
      "觸發秘計",
    ]);
  })

  it('keeps the existing selected owner and selector when multiple recipients are available', async () => {
    const wrapper = await mountSuspended(ChainChoice, {
      props: {
        ...chainProps,
        pouchOwners: ['p1', 'p2'],
      },
    })

    const owners = wrapper.get('[aria-label="選擇錦囊持有者"]')
    expect(owners.get('button').attributes('aria-pressed')).toBe('true')
    await owners.findAll('button')[1].trigger('click')
    expect(wrapper.emitted('select-pouch-owner')).toStrictEqual([['p2']])
  })

  it('disables second-card cells that match the pouch card element or level', async () => {
    const chainCards = [
      { id: 21, label: '金 2 級', element: 'Metal' as const, level: 2, secretStrategies: [] },
      { id: 22, label: '金 4 級', element: 'Metal' as const, level: 4, secretStrategies: [] },
      { id: 23, label: '火 2 級', element: 'Fire' as const, level: 2, secretStrategies: [] },
      { id: 24, label: '木 3 級', element: 'Wood' as const, level: 3, secretStrategies: [] },
    ]
    const wrapper = await mountSuspended(ChainChoice, {
      props: {
        ...chainProps,
        pouchCards: chainCards,
        pouchCard: chainCards[0],
        triggerCards: chainCards,
        triggerCard: null,
      },
    })

    const triggerMatrix = wrapper.get('[aria-label="連環觸發牌組矩陣"]')
    expect(triggerMatrix.get('[aria-label="選擇作為連環觸發牌：金 4 級，共 1 張，已選 0 張"]').attributes('disabled')).toBeDefined()
    expect(triggerMatrix.get('[aria-label="選擇作為連環觸發牌：火 2 級，共 1 張，已選 0 張"]').attributes('disabled')).toBeDefined()
    const legalCard = triggerMatrix.get('[aria-label="選擇作為連環觸發牌：木 3 級，共 1 張，已選 0 張"]')
    expect(legalCard.attributes('disabled')).toBeUndefined()
    await legalCard.trigger('click')
    expect(wrapper.emitted('choose-trigger-card')).toStrictEqual([[24]])
  })
})

describe('SplitEarthFormationChoice', () => {
  it('keeps formation selection local until it emits the chosen formation', async () => {
    const wrapper = await mountSuspended(SplitEarthFormationChoice, {
      props: {
        groups: [
          { ruleModuleId: null, formations: [{ id: 'weapon', name: '武器' }] },
          { ruleModuleId: 'five-directions-legend', formations: [{ id: 'azure-dragon', name: '東‧青龍' }] },
        ],
      },
    })

    await wrapper.get('[aria-label="選擇規則 五方傳說"]').trigger('click')
    expect(wrapper.find('[aria-label="選擇提供陣法的規則"]').exists()).toBe(false)
    await wrapper.get('[aria-label="選擇陣法 東‧青龍"]').trigger('click')
    expect(wrapper.emitted('select')).toStrictEqual([['azure-dragon']])
  })
})
