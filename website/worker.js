import { bootstrapEditorWorker } from '@jot-md/editor/worker';
await bootstrapEditorWorker({ endpoint: self, loadWasm: () => import('@jot-md/editor/wasm') });
