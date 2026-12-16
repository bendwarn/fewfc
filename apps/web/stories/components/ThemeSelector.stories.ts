import preview from '../../.storybook/preview'
import ThemeSelector from '~/components/ThemeSelector.vue'

const meta = preview.meta({
  title: '共用/外觀選擇器',
  component: ThemeSelector,
  tags: ['autodocs'],
})

export const Default = meta.story()
