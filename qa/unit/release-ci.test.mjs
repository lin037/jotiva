import assert from 'node:assert/strict';
import test from 'node:test';
import { verifiedRun } from '../../scripts/verify-release-ci.mjs';

function fixture() {
  const repo = { id: 1 };
  const pr = { merged_at: '2026-12-13', merge_commit_sha: 'squash', base: { ref: 'main', repo }, head: { sha: 'branch', repo } };
  const artifact = { name: 'jotiva-ci-tree', workflow_run: { id: 3, head_repository_id: 1, head_sha: 'branch' } };
  const run = { id: 3, workflow_id: 2, event: 'pull_request', head_sha: 'branch', conclusion: 'success' };
  const data = {
    'commits/squash/pulls': [pr],
    'actions/workflows/ci.yml': { id: 2 },
    'actions/artifacts?name=jotiva-ci-tree&per_page=100': { artifacts: [artifact] },
    'actions/runs/3': run,
  };
  return { pr, artifact, run, check: () => verifiedRun(path => data[path], 1, 'squash', 'tree') };
}

test('a squash release reuses a successful same-tree PR run', () => {
  assert.equal(fixture().check(), 3);
});

test('release fails closed on stale or unrelated CI evidence', () => {
  for (const change of [
    f => f.pr.merge_commit_sha = 'other',
    f => f.pr.base.ref = 'other',
    f => f.pr.merged_at = null,
    f => f.artifact.expired = true,
    f => f.artifact.name = 'jotiva-ci-other',
    f => f.artifact.workflow_run.head_repository_id = 9,
    f => f.run.workflow_id = 9,
    f => f.run.head_sha = 'other',
    f => f.run.conclusion = 'failure',
    f => f.run.event = 'push',
  ]) {
    const f = fixture();
    change(f);
    assert.throws(f.check, /Tag must point|No successful PR CI/);
  }
});
