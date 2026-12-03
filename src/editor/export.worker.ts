import { bootstrapEditorWorker } from "@jot-md/editor/worker";

// Export uses larger analysis batches in its dedicated worker.
void bootstrapEditorWorker({
  endpoint: self,
  loadWasm: () => import("@jot-md/editor/wasm"),
  backgroundBudget: { maxSourceLines: 16_384, maxBlocks: 8_192, maxUtf16Units: 1_048_576 },
});
