import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';

// A squash merge changes the commit ID. Only accept a receipt for the same
// files, from the successful CI run of the PR that produced the tagged commit.
export function verifiedRun(api, repositoryId, commit, tree) {
  const heads = new Set(api(`commits/${commit}/pulls`)
    .filter(pr => pr.merged_at && pr.merge_commit_sha === commit && pr.base.ref === 'main'
      && pr.base.repo.id === repositoryId && pr.head.repo?.id === repositoryId)
    .map(pr => pr.head.sha));
  if (!heads.size) throw new Error('Tag must point to a merged main PR from this repository');
  const workflow = api('actions/workflows/ci.yml');
  const name = `jotiva-ci-${tree}`;
  const { artifacts } = api(`actions/artifacts?name=${name}&per_page=100`);
  for (const artifact of artifacts) {
    const source = artifact.workflow_run;
    if (artifact.expired || artifact.name !== name || source?.head_repository_id !== repositoryId
      || !heads.has(source.head_sha)) continue;
    const run = api(`actions/runs/${source.id}`);
    if (run.workflow_id === workflow.id && run.event === 'pull_request' &&
        run.head_sha === source.head_sha && run.conclusion === 'success') return run.id;
  }
  throw new Error(`No successful PR CI run for tree ${tree}. Release stopped.`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { GITHUB_REPOSITORY, GITHUB_REPOSITORY_ID } = process.env;
  const read = (command, ...args) => execFileSync(command, args, { encoding: 'utf8' }).trim();
  const api = path => JSON.parse(read('gh', 'api', `repos/${GITHUB_REPOSITORY}/${path}`));
  const tree = read('git', 'rev-parse', 'HEAD^{tree}');
  const id = verifiedRun(api, Number(GITHUB_REPOSITORY_ID), read('git', 'rev-parse', 'HEAD'), tree);
  console.log(`Reusing PR CI run ${id} for tree ${tree}`);
}
