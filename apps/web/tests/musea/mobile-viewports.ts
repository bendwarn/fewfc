import { devices, type BrowserContextOptions } from '@playwright/test'

export function mobileViewports(model: string) {
  const device: BrowserContextOptions | undefined = devices[model]
  if (!device?.viewport || !device.screen) throw new Error('缺少手機視窗或螢幕尺寸 ' + model)
  return { viewport: device.viewport, screen: device.screen }
}

export const iphone16Pro = mobileViewports('iPhone 16 Pro')

export function allowsVerticalScroll({ width, height }: { width: number, height: number }) {
  return width < height && (width < iphone16Pro.viewport.width || height < iphone16Pro.viewport.height)
}
