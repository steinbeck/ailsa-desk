# Instructions for the AI

`solver.md` is what an AI gets that works on a case, `reviewer.md` what the one gets that tries to refute a conclusion. They
are part of the app: a run records the version it was made with (a hash of the text). Everything an AI must *not* be able to do is
prevented by the core, not asked for here.

Changes need a reason: which run went wrong, and which sentence would have helped. Runs on development data sets decide whether a
change stays (`docs/BLIND-TEST.md`); the blind sets never do.
