const mock = window.__heliosMock;
const tauri = window.__TAURI__;

export const isMock = Boolean(mock);

export async function invoke(command, args = {}) {
  if (mock) return mock.invoke(command, args);
  if (!tauri?.core?.invoke) {
    throw new Error('Мост Tauri недоступен. Запустите приложение Helios, а не страницу напрямую.');
  }
  return tauri.core.invoke(command, args);
}

export async function listen(eventName, handler) {
  if (mock) return mock.listen(eventName, handler);
  if (!tauri?.event?.listen) return () => {};
  return tauri.event.listen(eventName, (event) => handler(event.payload));
}
