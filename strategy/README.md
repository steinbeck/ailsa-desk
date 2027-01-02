# Instructions for the AI

`solver.md` is what an AI gets that works on a case, `reviewer.md` what the one gets that tries to refute a conclusion. They
are part of the app: a run records the version it was made with (a hash of the text). Everything an AI must *not* be able to do is
prevented by the core, not asked for here.

**Source.** The strategy comes from the [AILSA skill](https://github.com/steinbeck/ailsa) (MIT, Christoph Steinbeck), version 0.3.6: its content, not
its text, because an AI works here through commands and not with files. What became of each of its rules, and where the two differ and
why, is in [docs/dev/skill-comparison.md](../docs/dev/skill-comparison.md). What the core can see or enforce is in the core and not here.

**When the skill moves on.** `python3 tools/skill.py` says so, every week by itself (workflow *Skill*) and before each release. Then

1. go through what changed (the changelog of the skill, and `git diff` from the commit in `skill.json`) and add each rule to the page above;
2. change the instructions or the core where that page says "taken over";
3. set version, commit, tree and day in `skill.json`. Not before the first two: the file says what was compared, not what exists.

Changes need a reason: a rule of the skill, or a run that went wrong and the sentence that would have helped. Runs on development data sets
decide whether a change stays ([how, and what came of it](../docs/dev/strategy-comparison.md)); the blind sets never do
([docs/BLIND-TEST.md](../docs/BLIND-TEST.md)).
