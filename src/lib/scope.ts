/** Dispose subscriptions together, including ones registered after disposal. */
export function createScope() {
  const cleanup = new Set<() => void>();
  let disposed = false;
  return {
    add(stop: () => void) {
      if (disposed) stop();
      else cleanup.add(stop);
    },
    dispose() {
      disposed = true;
      for (const stop of cleanup) {
        cleanup.delete(stop);
        stop();
      }
    },
  };
}
