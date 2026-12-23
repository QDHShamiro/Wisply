// Firefox: everything else says `chrome`, but in a manifest v2 add-on only `browser` answers with promises.
globalThis.chrome = globalThis.browser;
