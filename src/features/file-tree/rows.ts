/** A folder owns its heading and all entries up to the next nested folder. */
export function containingFolderRow(element: Element | null) {
  return element?.closest(".workspace-files section, [data-archive-group]")
    ?.querySelector<HTMLButtonElement>(":scope > .library-line > button");
}
