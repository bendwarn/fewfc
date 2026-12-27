<script setup lang="ts">
import AnchoredSurface from '../../app/components/AnchoredSurface.vue'

defineArt(AnchoredSurface)

const base = {
  open: true,
  anchor: { top: 120, right: 220, bottom: 150, left: 140 },
  id: 'anchored-example',
  role: 'dialog',
  labelledby: 'anchored-example-title',
  placement: 'bottom-start',
} satisfies InstanceType<typeof AnchoredSurface>['$props']
</script>

<art title="AnchoredSurface" category="元件">
  <variant name="default" default>
    <AnchoredSurface v-bind="base">
      <section class="panel">
        <h2 id="anchored-example-title">錨定詳情</h2>
        <p>此面板會依觸發位置與視窗邊界調整。</p>
        <button type="button">檢視內容</button>
      </section>
    </AnchoredSurface>
  </variant>
</art>
