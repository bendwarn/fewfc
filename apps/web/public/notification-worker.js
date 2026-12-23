// 即時訊息由已登入的分頁接收。點擊通知時優先回到原房間。
self.addEventListener('notificationclick', event => {
  event.notification.close()
  event.waitUntil((async () => {
    const gameId = event.notification.data?.gameId
    const path = gameId ? '/rooms/' + encodeURIComponent(gameId) : '/rooms'
    const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true })
    const room = windows.find(client => new URL(client.url).pathname === path)
    if (room) await room.focus()
    else await self.clients.openWindow(path)
  })())
})
