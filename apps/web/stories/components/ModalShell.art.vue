<script setup lang="ts">
import ModalShell from '../../app/components/ModalShell.vue'

defineArt(ModalShell)

type Props = InstanceType<typeof ModalShell>['$props']

const base = {
  open: true,
  labelledby: 'modal-story-title',
  describedby: 'modal-story-description',
} satisfies Props
const closeDisabledProps = { ...base, closeDisabled: true } satisfies Props
</script>

<art title="ModalShell" category="元件">
  <variant name="open" default>
    <ModalShell v-bind="base">
      <header><h2 id="modal-story-title">確認房間設定</h2></header>
      <p id="modal-story-description">檢視設定後再繼續。</p>
      <button type="button">返回</button>
      <button type="button">確認</button>
    </ModalShell>
  </variant>
  <variant name="close-disabled">
    <ModalShell v-bind="closeDisabledProps">
      <header><h2 id="modal-story-title">確認房間設定</h2></header>
      <p id="modal-story-description">檢視設定後再繼續。</p>
      <button type="button">返回</button>
      <button type="button">確認</button>
    </ModalShell>
  </variant>
</art>
