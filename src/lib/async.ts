/** Tasks run in submission order. Each caller observes its own failure. */
export function createTaskQueue() {
  let pending = Promise.resolve();
  return {
    run<T>(task: () => Promise<T>) {
      const result = pending.then(task);
      pending = result.then(() => {}, () => {});
      return result;
    },
    idle: () => pending,
  };
}

export function createLatestGuard() {
  let version = 0;
  return () => {
    const current = ++version;
    return () => current === version;
  };
}
