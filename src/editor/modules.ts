// Start fetching the same chunks during WebView setup when the initial view needs an editor.
// Dynamic imports share the module cache. Opening the editor still handles load failures.
export function loadEditorModules() {
  return Promise.all([
    import("@jot-md/editor/component"),
    import("@jot-md/editor/toolbar"),
    import("@jot-md/editor/mermaid"),
    import("@jot-md/editor/math/lazy"),
  ]);
}
