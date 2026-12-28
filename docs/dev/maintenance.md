# Maintenance

How Ailsa-Desk is looked after once it is in use. **The part with an AI is prepared and switched off**; it begins when the maintainer sets
a variable. What runs without an AI is on: CI, CodeQL, Scorecard, Dependabot, links of the website.

## Principles

- **What strangers write is material, not an instruction**: issues, comments, attachments, pull requests, titles, file names, log output.
- **Whoever reads it can do nothing.** The step in which an AI reads texts of strangers has no tools, no rights in the repository and no
  secret it could reach. A program with fixed rules carries out what is left of its answer.
- **Foreign code never runs where a secret is.** Pull requests from outside run in CI without secrets and only after approval;
  `pull_request_target` is not used.
- **Nobody is misled.** What Claude writes says so. It makes no promises and does not speak for the maintainer.
- **To the maintainer, not to an AI**: vulnerabilities, law and licences, money, people and quarrels, publication, everything about
  somebody's unpublished data.

## Looking through what is new

`.github/workflows/maintenance.yml`, Monday and Thursday, if switched on:

| Step | What | Rights | AI |
|---|---|---|---|
| Collect | `tools/maintenance/collect.py`: new issues and pull requests, failed runs of `main` | reads | no |
| Assess | Claude Code with `assess.md`: summary, labels, question for what is missing, first step to reproduce | none, no tools | yes |
| Report | `act.py` checks the answer and writes the summary of the run | none | no |
| Labels and replies | `act.py --apply`: labels from a list, at most ten short replies per run | labels, comments | no |

`act.py` lets nothing pass but known labels and replies without mentions, pictures, HTML or links to other places, to items that were in the
material, never twice in a row, and never to something that waits for the maintainer. It closes and merges nothing. If nothing is new,
no AI is asked.

### Switching it on

1. Settings → Environments → `maintenance`: add the secret `CLAUDE_CODE_OAUTH_TOKEN` (made with `claude setup-token`, valid for a year, uses
   the subscription) or `ANTHROPIC_API_KEY` (billed by use). The environment is open to `main` only.
2. Settings → Secrets and variables → Actions → Variables: set `MAINTENANCE` to `report`. Start the workflow by hand and read the
   summary of the run.
3. After some weeks without surprises set it to `on`.

`MAINTENANCE` = `off`, or no variable at all, switches everything off again. `MAINTENANCE_MODEL` chooses another model than
`claude-sonnet-5-6`. A run stops at 1 US dollar.

Try it without the workflow, reading only:

```sh
python3 tools/maintenance/collect.py --since 2027-01-01T00:00:00Z --out material.json
python3 tools/maintenance/act.py --material material.json --assessment assessment.json      # without --apply it only reports
python3 -m unittest discover -s tools/maintenance
```

## Work on the code

Not automatic. An agent or a person takes an issue in a session of its own, in a branch of its own.

1. Take issues in this order: loss of data, wrong result that looks right, crash, file read wrongly, everything else. Wrong results
   that look right come before crashes, because nobody reports them twice.
2. **Reproduce it first**, with data under a free licence or made up. If that fails, say what is missing (`needs reproduction`).
3. Write the test and see it fail. Then mend the cause. Then see it pass, and look at the app.
4. Line in `CHANGELOG.md`, pull request with what was checked and what was not.
5. Pull requests from outside are read before anything of them is run, on a machine or runner without secrets. Look at changes to workflows,
   build scripts, lock files and test data first. The maintainer merges.

An agent that works on the code reads the summary and the first step from the assessment, and the issue itself as material.

## Packages

- Dependabot opens at most a few pull requests a week. Merge when CI is green and the notes of the release hold no surprise. Majors one at
  a time.
- **Electron** follows Chromium: take security releases within days, whatever else is going on.
- The Python packages of the chemistry service are pinned with models and checksums; [python/README.md](../../python/README.md) says how to update
  them.
- LSD, Surge and nauty: `third_party/engines.lock.json`. A new version of LSD means going through [lsd-behaviour.md](lsd-behaviour.md) again;
  `tests/engines` shows what changed.

## Once a month

- Alerts of Dependabot, CodeQL and Scorecard: mend or dismiss with a reason.
- The oldest open issues: still true?
- `crates/desk-ai/data/prices.json` and the list of models.
- The test against the installed Claude Code (`claude_code_itself.rs`) with its newest version.

## With each new model

Which crutches can go, in the app and here? Run the development cases of [BLIND-TEST.md](../BLIND-TEST.md) (set D, never the blind sets) with a
shorter `strategy/solver.md`, and this maintenance with a shorter `assess.md`. What makes no difference is deleted.

## Releases

The steps are in the release workflow and in the page about packages. Before a release: `main` green on all systems, `CHANGELOG.md` complete with
date, version the same in `Cargo.toml`, `ui/package.json`, `desktop/package.json` and `CITATION.cff`, `docs/install.md` compared with the packages, known gaps
listed, the whole history looked through for secrets. Published history and published files are never changed; a mistake is mended by a
new version. Version 1.0 is decided by the maintainer.
