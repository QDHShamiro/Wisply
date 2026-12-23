// Firefox: what happens in a watched tab, told with the names and fields of Chromium's debugger, so cdp.js and
// proof.js read one kind of event.
const listeners = [];

export function listen(fn) {
  listeners.push(fn);
}

export function fire(tabId, method, params) {
  for (const fn of listeners) {
    try {
      fn(tabId, method, params);
    } catch (e) {}
  }
}
