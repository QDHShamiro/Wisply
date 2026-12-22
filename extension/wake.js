// Wisply opens this page when the background worker no longer answers. On a nearly full disk the browser drops the
// worker's entry and writes it again only when it starts, or when the extension is loaded anew.
chrome.runtime.reload();
window.close();
