// 命名靈感來自官網的《尋》、《星寂》與《神韻的吟詠》。https://www.cfecards.org/story
export const COMPUTER_PLAYER_NAME_POOL = [
  '聞溪', '葉知弦', '沈照微', '江聽霜', '林拾音',
  '周礪鋒', '柳望岑', '顧聽潮', '溫映星', '蘇懷磬',
  '紀沉砂', '杜晴嵐', '梁星渡', '衛鳴泉', '桑靜禾',
  '秦照硯', '簡燼舟', '晏尋岫', '喬觀瀾', '唐棲槐',
] as const

export function computerPlayerLabel(name: string): string {
  return `${name}（電腦）`
}
