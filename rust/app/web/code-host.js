// The browser's side of src/code/browser.rs. The editor (web/src/code.ts) is fetched when the first file is opened.
let library;
export async function mountCode(element, name, text, language, readonly, changed, state) {
  library ??= import(new URL('code/main.js', document.baseURI).href).catch((e) => {
    library = undefined;
    throw e;
  });
  return (await library).mount(element, name, text, language, readonly, { changed, state });
}
