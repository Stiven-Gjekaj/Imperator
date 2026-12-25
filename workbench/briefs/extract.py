import json,re
p='/Users/stiven/.claude/projects/-Users-stiven-Documents-Works-Coding-Imperator/e03332cf-4ecc-43bb-8520-557a57752c75.jsonl'
shared='''
## The shared folder

This replaces each sentence above about a worktree, a branch of your own, or the root `Cargo.toml`.

All sessions work in the same folder `/Users/stiven/Documents/Works/Coding/Imperator`, on the branch `v2`. So:

- Change only the files that you own. Never change, format, stage, restore or stash a file of another session.
- Never use `git switch`, `git checkout`, `git stash`, `git reset`, `git rebase`, `git commit --amend`, `git add -A`, `git add .`, or `git commit -a`. Commit with the paths: `git add <your new files>` and then `git commit -m "..." -- <your files>`. If `.git/index.lock` exists, wait and try again.
- The empty crates are in the workspace. Do not edit the root `Cargo.toml`. Write the version of a new dependency in the `Cargo.toml` of your own crate. `Cargo.lock` is shared: put it in your commit when you add a dependency.
- Use your own build folder, so that the sessions do not wait for each other: `export CARGO_TARGET_DIR=/Users/stiven/Documents/Works/Coding/Imperator/target/sessions/{name}`. Build with `-j 3`.
- Format only your packages: `cargo fmt -p <package>`. During the work, check and test only your packages with `-p`. Another crate can be broken for a short time. Do not repair it. At the end, try the checks of the full workspace one time, and report a failure that is not yours.
- Save your work in small commits often. Work in progress must compile before you commit it.
'''
for l in open(p):
    try:d=json.loads(l)
    except Exception: continue
    c=(d.get('message') or {}).get('content')
    if not isinstance(c,list): continue
    for b in c:
        if b.get('type')=='tool_use' and b['name'].endswith('start_session') and b['input'].get('name','').startswith('v2-'):
            i=b['input'];n=i['name']
            open(f'/Users/stiven/Documents/Works/Coding/Imperator/workbench/briefs/{n}.md','w').write(f"# {i['title']}\n\n{i['background']}\n\n{i['prompt']}\n{shared.replace('{name}',n)}")
