// Environment for tests that run `git` against a throwaway repo.
//
// Inside a git hook (pre-push runs `vitest related`) git exports GIT_DIR,
// GIT_INDEX_FILE, GIT_WORK_TREE and friends pointing at the REAL repository.
// A child `git init` / `config` / `commit` in a temp dir then ignores its cwd
// and rewrites the real repo. Every git-spawning test passes this env instead
// of inheriting process.env.
//
// Every GIT_* variable is dropped (repository redirection, config injection,
// object stores), then a fixed identity is set so no test writes `user.*`.

const IDENTITY = {
  GIT_AUTHOR_NAME: 'Test',
  GIT_AUTHOR_EMAIL: 'test@example.com',
  GIT_COMMITTER_NAME: 'Test',
  GIT_COMMITTER_EMAIL: 'test@example.com',
};

export function isolatedGitEnv(base = process.env) {
  const env = {};
  for (const [key, value] of Object.entries(base)) {
    if (!key.startsWith('GIT_')) env[key] = value;
  }
  return { ...env, ...IDENTITY };
}
