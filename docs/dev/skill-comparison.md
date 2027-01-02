# The AILSA skill and the instructions of the app, rule by rule

The [AILSA skill](https://github.com/steinbeck/ailsa) (MIT) is the source of the strategy the AI in this app works by. It was written for a team
of agents that write LSD files by hand on a command line; here one AI gives commands and the core does the writing. So its content is taken over, not
its text. This page says for every rule about chemistry what became of it.

Compared on 2027-01-02: skill **0.3.6**, all of its agents, references, the command `case` and its changelog, with its decisions and its
benchmark, against the instructions of Ailsa-Desk 0.1.3. Lines named for *solver* are those of 0.1.3. `strategy/skill.json` holds the state that was
compared; `python3 tools/skill.py` says whether the skill has moved on since. Then the new rules are gone through here first, and the file is set to
the new state after that.

How to read it

- Skill files: *chemist*, *engineer*, *analyst*, *advocate*, *diagnostic* = `agents/ailsa-….md`; all others = `references/….md`.
- App files: *solver*, *reviewer* = `strategy/….md`. `checks.rs`, `candidates.rs`, `reasons.rs`, `insight.rs`, `stability.rs`, `propose/…`,
  `ai/…` lie in `crates/desk-app/src/`; `lsd/input.rs`, `check.rs`, `search.rs`, `insight/…` in `crates/case-engine/src/`; `model/…`,
  `exec/…`, `problem_of.rs` in `crates/desk-core/src/`.
- **taken over**: was missing, and where it is now. `already there`: an instruction said it. `enforced by the core`: code does it or reports
  it. `left out`: with the reason.
- What only steers the team, its files or the command line is summed up in one row for each topic.

Whether the new instructions are at least as good as the old ones was measured afterwards, see
[strategy-comparison.md](strategy-comparison.md). That measurement is small and says nothing about a single sentence.

## Peaks and number of lines

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| Thresholds are a multiple of the noise, never a share of the strongest peak. | chemist, Pitfalls 9 and 11 | `peaks.pick` takes `min_snr`, `docs/dev/commands.md` (peaks.pick) | enforced by the core | There is no other way to pick. |
| Below five times the noise nothing is a line, whatever the spectrum looks like. | chemist, Pitfall 9, Spectral Quality | *solver* 27–28: start at 8, then "look lower", without an end | **taken over** | *solver* step 2. |
| A line between 160 and 180 ppm above the floor is a real C=O; whoever strikes it out loses the right structure before the search. | chemist, Pitfall 10 | *solver* 28 "weak quaternary ones"; no word on C=O | **taken over** | *solver* step 2. |
| Add up the double bond equivalents that are accounted for; a deficit points to a lost C=O or to rings. | chemist, DBE Self-Check | `case.look` states the number (`ai/describe.rs`, `overview`); nobody compares it | **taken over** | *solver* step 2. The search makes up a deficit with rings, without a message. |
| More lines than carbons: the excess is not the compound; pick again at the floor instead of deleting by hand. | chemist, Pitfall 9 | *solver* 27–28; `propose/conclude.rs:338` (`why_foreign`) gives the reason for each line left out | already there | The app also knows solvent and impurities, which the skill does not mention. |
| Fewer lines than carbons usually means equivalent atoms, not missing data. | chemist, Pitfall 1 | *solver* 28; carbons without a line are entered as open (`propose/mod.rs:311`, `put_hidden`) | already there | |
| An HMBC peak on the position of an HSQC peak is a one-bond leak and no correlation. | chemist, 1J Leakage; lsd-reference, HMBC; diagnose-zero-solutions, Check 3 | `propose/links.rs:215` and `:248` (own carbon excluded), `:270` (satellites rejected) | enforced by the core | Also recognises the two satellites beside the proton, which a comparison of positions misses. |
| Look for HMBC peaks only where a known carbon and a known proton cross. | chemist, Pitfall 3 | `propose/links.rs` (`hmbc`, guided search) | enforced by the core | Strong peaks without a carbon are kept and named (`checks.rs:1191`). |
| State the quality of the spectra as numbers, without grades. | chemist, Spectral Quality | height/noise in `peaks.look` and `links.look` (`ai/describe.rs`) | enforced by the core | |
| *Process:* read-only data folder, formula file beside the data, work folder, pick commands, message fields. | case, parse_arguments; chemist, Message protocol | – | left out | Files and command line. The formula file is part 1 of the assignment. |

## Multiplicity

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| Order of evidence: sign in the DEPT-135, HSQC, HMBC, shift, statistics. | chemist, Chemistry-First Hierarchy | `propose/weigh.rs:106`, `:225`, `:296` weigh all of them together; *solver* 30 | enforced by the core | A weighing instead of a ranking: a wrong sign costs a factor of about 300, so it decides in practice. |
| Whether an HSQC is edited is read from the program, not judged by eye. | multiplicity-ambiguity, Trigger | `case.look` says edited, not edited or unknown (`ai/describe.rs:130`) | enforced by the core | |
| If the spectra leave CH, CH2 and CH3 open, search every partition that fits formula and hydrogens. | multiplicity-ambiguity; lsd-search, Per-family search | several values for `hydrogens` in `atoms.set`: every combination is searched; *solver* 30–31 | enforced by the core | |
| At most three such families, chosen by plausibility, the rest named. | multiplicity-ambiguity, Cap | up to 1000 combinations; what was cut off is the outcome `CombinationLimit` and an objection (`checks.rs:450`) | left out | The cap is a budget of the agent team. Choosing by plausibility could drop the right one. |
| Rank all families together, never each for itself. | lsd-search, Per-family search | one list for all combinations (`search.rs:699`, `:709`) | enforced by the core | |
| A conclusion needs every viable family searched, however good the fit of another one. | coordinator-gates, Coverage gate | open alternatives: as above. A count that was *decided* too early is not noticed | enforced by the core | Holds for what was left open. The rest is the next row. |
| A correlation that is short only with other hydrogen counts is a reason to search those counts. It must not be explained away. | advocate, G-MULT | only if nothing fits: `why_nothing` tries other counts for every pair of atoms (D-120). If something fits, nothing | **taken over** | *solver* step 7. |
| Hydrogens do not add up: first OH and NH, carbon counts last and only with DEPT evidence. | chemist, Pitfall 6 | `propose/mod.rs:384` (`put_others`) puts the rest on O, N, S; `reasons.rs:69` names a wrong balance; *solver* 31 | enforced by the core | |
| One carbon with two proton shifts is still one CH2. | lsd-reference, HSQC | *solver* 31; one statement per atom (`lsd/input.rs:68`) | already there | |

## Hybridisation and heteroatoms

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| A clear majority at a shift decides the hybridisation, a split one leaves it open. | chemist, Interpretation Rules | `propose/conclude.rs:272`: excluded below 2 %, with the proton shift as second witness; *solver* 33 | enforced by the core | See contradiction 7. |
| The number of sp2 atoms is even. | lsd-reference, Hybridisation; validation-checks | `insight/obstacles.rs:42`, in words in `reasons.rs:81` | enforced by the core | |
| Hybridisation counts double bonds: N of an amide or of a pyrrole NH is sp3, of a pyridine sp2. Mixing them up is common. | lsd-reference, MULT | described at the type (`model/problem.rs:9`); one such error makes the count odd and is named, **two cancel out and nobody notices** | **taken over** | *solver* step 4. |
| No bond to O or N from a shift or from statistics alone. Needed is a correlation, an exchangeable proton or several independent signs. | lsd-reference, Heteroatom constraints; inventory-validation, G-PROP-EVIDENCE | *solver* 34 and 44 "shifts beyond doubt"; `checks.rs:994` names entered bonds no correlation supports, after the fact | **taken over** | *solver*, What counts: a shift alone places no oxygen or nitrogen. |
| An aromatic carbon at 145 to 160 ppm may carry O or only carbon. | chemist, Pitfall 5 | no | **taken over** | *solver*, What counts: a shift alone places no oxygen or nitrogen. |
| If carbon is the more likely neighbour at a shift, a heteroatom is never entered. | chemist, Pitfall 5; G-PROP-EVIDENCE (b) | no such statistics in the app | left out | Covered by the rule above. Numbers the AI does not get cannot be misread. |
| A C=O may be entered as a bond if the carbon has no hydrogen, lies at 160 to 220 ppm, the formula has O and the surroundings are clear. | chemist, Carbonyl exception | *solver* 34 "a ketone at 200 ppm has to be stated … once" | already there | The lower limit is contradiction 6. |
| Ignore what statistics say about an element the formula lacks. | chemist, Pitfall 7 | atoms come from the formula only; a list unlike the formula is not searched (`problem_of.rs:110`) | enforced by the core | |
| A table without data about bonds between heteroatoms excludes nothing. | chemist, HHB | nothing of the kind is excluded | left out | No such table. |
| Protons on O and N take part: with a correlation of their own they need their shift on that atom. | lsd-reference, HSQC, Heteroatom protons | possible: `propose/links.rs:60` takes protons of all elements, `lsd/input.rs:68` declares them. No instruction says so | **taken over** | *solver* step 5. |
| "Unconstrained" heteroatoms cause too many structures; add bonds or rules. | diagnose-solution-explosion, Check 4; intervention | *solver* 44–45 says the opposite | left out | Contradicts the skill's own evidence rule. |
| *Process:* quoting raw frequencies, the inventory of applied and pending statistics. | inventory-validation | – | left out | Bookkeeping of the team. |

## HMBC: selection and long-range couplings

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| A weak HMBC peak above the noise is a real signal; do not lose it. | chemist, Pitfall 11 | held, visible, and measured against the candidates (`checks.rs:914`, `evidence`) | enforced by the core | "Real" and "short" are two things, see contradiction 1. |
| Judge a weak peak by its noise ratio, not by its share of the strongest, and use it. | chemist, Pitfall 11 | `propose/links.rs:30` holds it back below 25 to 40 % of the strongest *of the same proton*; *solver* 13–15 | left out | Contradiction 1. |
| Name possible couplings over four bonds, never drop them silently. | chemist, 4J Detection | `held` with its reason; strong ones somebody rejected are listed (`checks.rs:1084`) | enforced by the core | |
| Suspect every correlation between a proton at 0 to 55 ppm carbon and an aromatic carbon. | chemist, 4J Heuristic | no | left out | The window also holds all two- and three-bond correlations of benzylic protons, so it mostly points at right ones. That strong 4J couplings cannot be told is a known gap of the app, too (`docs/dev/proposals.md`). |
| Add correlations in batches of three to five and watch the number. | engineer, Incremental HMBC strategy | after every change the number of structures is counted (`ai/tools.rs:540`); `what_if`, `rounds.look`, `why_nothing` | left out | The order of the entries does not change the result, and what each one does can be asked. Steering by the number is what *solver* 16 forbids. |
| Trust first what is unique in carbon and proton, strong, and leads to a carbon without hydrogen. | engineer, Selection criteria | `links.propose` keeps every atom that fits; `common.look` names the most useful missing one | enforced by the core | The last criterion returns in the check `unreached`. |
| Carbons the measurement does not separate are both named; such an open correlation is never narrowed without a reason. | diagnose-zero-solutions, Check 5; validation-checks, Grouped HMBC | `links.propose` keeps all, `checks.rs:1228` lists them, narrowing is `links.set` with a reason; *solver* 38–39 for protons | enforced by the core | In *solver* 38 "Protons" could become "Protons or carbons". |
| A carbon without hydrogen and without any correlation floats: detect it. | diagnose-solution-explosion, Check 3 | only for bonds of the first candidate (`checks.rs:994`) and as "open neighbours" in `common.look` | **taken over** | In the core now: check `unreached`, with the held correlations that lead there. |
| For such a carbon search its row in the HMBC again, down to the noise. | diagnose-solution-explosion, Check 3; ENTSCHEIDUNGEN, Peak thresholds | *solver* 44 "which evidence is not yet used?" | **taken over** | check `unreached`; *solver* step 6, too many. |
| A single correlation to a carbon without hydrogen deserves more trust. | chemist, Quaternary Carbon Sparsity | no | left out | Being the only one makes it important, not certain. |
| Never write a longer reach without an exception for it, or LSD cuts it silently. | validation-checks, Path lengths | `lsd/input.rs` (`links`) writes `ELIM` with the right count, the rest is checked afterwards | enforced by the core | Same finding in `docs/dev/lsd-behaviour.md`. |

## COSY

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| For LSD a COSY line is a bond, and a general tolerance does not touch it. | lsd-reference, Equivalent atoms (0.3.5) | `lsd/input.rs:193` (`loosened`) writes a range when long couplings are allowed; lines by hand aside | enforced by the core | |
| Derive pairs of neighbours in a symmetric ring with the tool, never by hand. | lsd-reference; validation-checks, COSY pairs | equivalence is an entry of its own (`atoms.set_equivalents`), checked on the finished structure (`check.rs:133`) | left out | The app needs no COSY lines to express symmetry. |
| Cross-peaks of a measured COSY. | – (the skill has no step for them) | *solver* 38, `propose/links.rs` (`cosy`, `never_neighbours`, `room`) | left out | Nothing to take over. |

## Symmetry and equivalence

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| Compare heights of 13C lines only within one kind (aromatic CH with aromatic CH). | chemist, Intensity-Symmetry Check | `propose/weigh.rs:73` (`heights`) separates carbons with and without hydrogen; integrals count as well | enforced by the core | |
| Equivalence that is not entered multiplies the structures. | lsd-reference; diagnose-solution-explosion, Check 5 | classes of atoms in the problem; known gap for very symmetric molecules (`docs/dev/lsd-behaviour.md`) | **taken over** | check `unreached`; *solver* step 6, too many. |
| Two equivalent methyl groups sit on one carbon: enter both bonds. | lsd-reference, Equivalent atoms | no | left out | An assumption. In a symmetric molecule they may sit on two equivalent carbons. |

## Search: nothing fits, too much fits

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| Nothing fits: sp2 count, hydrogens, one-bond leaks, single correlations, then the rest. | engineer, Zero-solution recovery; diagnose-zero-solutions | `reasons.rs` (`impossible`) without a search; `why_nothing` tests every entry and every pair of atoms; *solver* 41–43 | enforced by the core | |
| Look at all causes, not only at the first one found. | diagnostic, Rules | `why_nothing` gives single entries, groups, the core of the conflict and atoms, and says if time ran out (`ai/tools.rs:255`) | enforced by the core | |
| No tolerance for long couplings in the first search. | lsd-reference, ELIM; validation-checks, ELIM usage | `long_range` is 0 by default (`model/problem.rs:274`) | enforced by the core | |
| If nothing fits, allow long couplings last, one at a time, at most three; then the fault lies elsewhere. | lsd-reference, ELIM escalation | *solver* 41–43 does not mention it; the core accepts up to 9 | **taken over** | *solver* step 6, nothing fits. |
| The last suspect is the molecular formula. | diagnose-zero-solutions; advisory-templates, Likely causes | `checks.rs:1263` says no mass supports it; *solver* only 56 | **taken over** | *solver* step 6, nothing fits. |
| Exclude rings of three and four atoms in every search, except with a carbon at 45 to 55 ppm and O. | lsd-reference, Filter block | no ring is excluded (`model/problem.rs:276`, D-23); *solver* is silent | **taken over** | Turned round: *solver* step 6 says that small rings are allowed, how to forbid them and that this is an assumption. See no. 5 below. |
| Do not force an aromatic ring; it has to follow from the entries. As a last resort and declared. | engineer, workflow 11; ENTSCHEIDUNGEN, LSD | no | **taken over** | *solver* step 6, no candidate has the ring. |
| A list cut off at the limit is incomplete. | lsd-search, DUPL and MAXS | own outcome, objection (`checks.rs:450`), "INCOMPLETE" to the AI (`ai/describe.rs`, `says`) | enforced by the core | |
| Keep every assignment of the signals. | lsd-search, DUPL and MAXS | `lsd/input.rs:63` | enforced by the core | |
| Put the best fragment of a database into every search as a condition. | lsd-search, Fragment goodlist; engineer, workflow 5 | no database; `fragments.add` only with a reason | left out | A guess by shifts as a hard condition. The published benchmark ran without it. |
| Ten structures or fewer are the goal; ten rounds are the end; less than 10 % change is a stall. | monitoring; engineer, Stopping conditions | *solver* 16–18, 44–45 | left out | Contradiction 8. |
| Conditions must not get lost from one round to the next. | constraint-inventory; advocate, Constraint diff | the project holds them; `rounds.look` shows each change, `rounds.restore` goes back | enforced by the core | |
| Near the limit of a run stop trying and declare the best that is known. | case and monitoring, Time budget (0.3.2) | the run ends at the limit; the AI hears of it only then (`crates/desk-ai/src/link.rs:503`) | **taken over** | In the core now: from 80 % of a limit on the AI is told once (`Link::nearly_over`). |
| *Process:* loop patterns, counters, advisories, escalation after ten cycles, file checks, approvals by hash. | loop-patterns; intervention; validation-checks | – | left out | Steering of several agents. The cases behind them appear above. |

## Ranking and plausibility

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| Compare atom by atom, not with the nearest line. | analyst, Atom-by-atom ranking | `candidates.rs` (`observed`, `list`) | enforced by the core | |
| Order by how well all shifts are explained, given the uncertainty of each, not by the mean deviation. | analyst, Ranking Order | order by evidence (`python/ailsa_desk_chem/ranking.py:86`, `candidates.rs:384`) | enforced by the core | |
| A small gap is a tie: name the second and the carbons that decide. | analyst, Near tie | below a factor of ten `tied` (`candidates.rs:23`, `:385`), objection (`checks.rs:748`); *solver* 46, 53 | enforced by the core | |
| A carbon in surroundings the prediction does not know never rules a candidate out; look past the first place. | analyst, Judging the ranking (0.2.2) | the mark is shown, "count for nothing" for the structure spoken of (`checks.rs:616`) | **taken over** | *solver*, What counts: the order of the candidates. |
| Functional groups and shifts have to agree. | analyst, Check 1 | *reviewer* 13–14, *solver* 19–20 | already there | |
| Double bond equivalents of a candidate agree with the formula. | analyst, Check 2 | follows from the search | enforced by the core | |
| Strained rings and unstable groups (O–O) that nothing measured supports are flagged; N–N and N–O are normal. | analyst, Checks 3 and 4 (0.3.6) | only double bonds at bridgeheads (`search.set`, `bredt`) | **taken over** | check `rare_group`: O–O bonds and rings of three or four atoms in the structure spoken of. N–N and N–O bonds are not named. |
| Whether a skeleton is common is no argument, in either direction. | analyst, Check 4 (0.3.6) | *solver* 21–22 only for the compound as a whole | **taken over** | *solver*, What counts: never from familiarity; *reviewer*, last paragraph. |
| At least four lines at 110 to 160 ppm and no candidate with an aromatic ring: something excluded it. | analyst, Check 5; validation-checks, Aromatic ring | no. A bad fit is reported (`checks.rs:583`) but not this cause | **taken over** | In the core now: check `aromatic_missing`, from six carbons at 110 to 160 ppm, if the equivalents leave room for a ring and even the first candidate fits badly. Four lines are too few: two C=C do it, and a polyene or quinone that fits lacks nothing. |
| Few candidates, all implausible: go back to the peaks once, in the order lost C=O, equivalence, multiplicity. | loop-patterns, Quality Convergence Failure; advisory-templates | *solver* 19–20 "go back to your entries"; `checks.rs:583` points to weak correlations and hydrogen counts | **taken over** | *solver*, What counts: the order of the candidates. |
| *Process:* SMILES files, canonical form before prediction, accurate tier, ranking ids. | analyst, CLI Reference | fixed in the app (D-24) | left out | |

## Confidence and conclusion

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| A carbon without hydrogen and without correlation is weakly supported, and the conclusion says so. | analyst and chemist, Downgrades | `checks.rs:994` goes into the draft of the conclusion (`conclude.rs`, `draft`) | enforced by the core | |
| State high, medium or low confidence. | analyst, Per-Structure Confidence | *solver* 60–61, D-10 | left out | Contradiction 9. |
| Kinds of ending: proposal, several fit, nothing fits, data not sufficient. | run-record, Declaring the result | `conclusion.declare`, *solver* 54–56 | already there | |
| The rival that is not excluded and the measurement that would settle it belong to the result. | analyst, Declaration draft | *solver* 54–55; offered as needed in the draft (`conclude.rs`, `draft`). The core does not refuse a conclusion without it (`exec/conclude.rs`, `declare`) | already there | |
| Argue from data and connectivity, never from a compound class, a natural source or biosynthesis. | all agents, Neutral wording (0.3.6) | *solver* 21–22 speaks of recognising the compound, not of classes | **taken over** | *solver*, What counts: never from familiarity; *reviewer*, last paragraph. |
| A trivial name from memory is not given as a fact; an isomer name not if the data leave the isomer open. | analyst, Identity Derivation; advocate, G-IDENT | no | **taken over** | *solver*, What counts: never from familiarity; *reviewer*, last paragraph. |
| The name comes from a database tool after the ranking. | analyst, Identity Rendering | the AI has no such tool, and asking for one is refused and recorded (`ai/tools.rs`, `unknown`; D-31) | left out | Looking up is the person's step. |
| Elucidation never looks the compound up. | case, objective; ENTSCHEIDUNGEN, Architecture | D-31, *solver* 2 | enforced by the core | |

## Cross-check by a second AI

| Rule | Where in the skill | In the app today | Verdict | Reason or proposed wording |
|---|---|---|---|---|
| A second, independent look before the result counts. | coordinator-gates; advocate | `ai.review` with *reviewer*; the reviewer does not see the reasons (`ai/blind.rs:42`) | enforced by the core | Started by a person, not a condition for a conclusion (D-122). |
| Every input is reviewed before the solver runs. | advocate; validation-checks | – | left out | What it looks for (lost conditions, syntax, parity) cannot happen here or is reported. |
| A bond to O or N without evidence blocks. | advocate, G-PROP-EVIDENCE | *reviewer* 6–7 asks for hybridisation, not for bonds | **taken over** | *reviewer* step 1. |
| Evidence for another multiplicity demands a search; an argument does not close it. | advocate, G-MULT | no | **taken over** | *reviewer* step 1. |
| An objection says what would satisfy it. | intervention, Review loop stalls (0.3.0) | *reviewer* 19 "one sentence with the ids" | **taken over** | *reviewer*, Verdicts. |
| *Process:* channels, copies, severity words, recorded verdict of a silent reviewer. | advocate; coordinator-gates | – | left out | |

## Where the two say different things

1. **Weak HMBC peaks.** *Skill* (chemist, Pitfall 11): above the noise a weak peak is real, judge it by its noise ratio and not by its share;
   above all, couplings over three bonds in aromatic rings are "frequently far weaker" than those over two. *App* (`propose/links.rs:23–36`, *solver*
   13–15, D-25): below 25 to 40 % of the strongest correlation of the same proton it is held back; in aromatic rings those over two and four
   bonds are small beside the one over three. *Reasons:* the skill wants not to lose ring correlations to a threshold set by the strongest peak
   of the whole spectrum; the app fears a hard condition that is wrong. *Evidence:* on the app's 19 development cases 67 % of the correlations below a
   tenth of the strongest were longer than three bonds, 47 % at 0.1–0.2, 19 % at 0.2–0.3, 2 % above 0.4 (`docs/dev/proposals.md`; computed
   from its table). On the chemistry the app agrees with the textbooks: in benzene rings three-bond couplings of 7 to 8 Hz stand beside two-bond
   ones of 1 to 3 Hz. **Keep the app.** Both agree on what matters most: not the strongest peak of the spectrum is the measure, and nothing weak is
   thrown away. A held correlation to an otherwise unreached carbon is the first one to look at.
2. **Thresholds.** *Skill:* 5 times the noise for every spectrum. *App:* 13C at 8 (*solver* 27, `propose/mod.rs:36`), HMBC and COSY at 10, HSQC at 7
   (`propose/links.rs:223`, `:554`, `propose/evidence.rs:392`). The two programs measure noise in different ways, and nobody has compared the numbers.
   **Keep the app's start and take 5 as the lower end when something is missing**. The factor should be checked once on the same spectrum.
3. **When long couplings are tried.** *Skill* (lsd-reference, ELIM escalation): only if nothing plausible fits, and stop at the first number that gives
   something. *App* (*solver* 48, D-15, `checks.rs:817`): once before every conclusion, also when a structure fits. *Reasons:* the skill avoids
   a large set; the app has a published case in which the wrong structure comes first until two long couplings are allowed. **Keep the
   app**; a structure left over under too strict conditions is what the skill itself warns of elsewhere. From the skill comes the order if nothing
   fits.
4. **Sign of the DEPT.** *Skill* (nmr-basics): negative is CH2, never invert. *App* (`propose/weigh.rs:543`, `upright`): a DEPT, APT or edited
   HSQC turned over as a whole is read the other way if that agrees better with the shifts, and says so. **Keep the app.** People phase
   spectra both ways; the rule of the skill means single lines, and there the app does not invert either.
5. **Rings of three and four atoms.** *Skill* (lsd-reference, Filter block): excluded in every search, with one exception for epoxides; loss of
   the exclusion counts as an error. *App* (D-23): nothing excluded, because it is an assumption and a default would hide it. **Keep the app**, and
   tell the AI of the means and of its price. The skill has softened its own check since 0.2.1.
6. **Where a C=O is certain.** *Skill:* from 160 ppm, and in the same file aromatic carbons are ambiguous up to 160 ppm. *App:* "a ketone at
   200 ppm". Aromatic carbons with oxygen, pyridones and C=N reach beyond 160 ppm, so 160 to 170 ppm is not certain by shift alone. **Keep the app's
   "beyond doubt"**; if a number is wanted: above about 185 ppm, or above 165 ppm without hydrogen *and* with a correlation or a mass or infrared
   sign for the group. (Judgement of this page, not of either source; the instructions say so now.)
7. **90 to 115 ppm.** *Skill* (nmr-basics; chemist, Detection Commands): "anomeric carbons, alkenes", but asks its statistics only from 120 ppm on, and
   its files take one hybridisation per atom. *App* (*solver* 33): both open. The app's own table (`propose/carbon_kinds.json`, without N) gives sp3 a
   share of 31 % at 90–92.5 ppm, 74 % at 100–102.5, 9 % at 107.5–110 and about 1 % from 110 on. **Keep the app.** 90 to 110 ppm would describe it
   better than 115; harmless as it is.
8. **Few structures as a goal.** *Skill:* ranking begins at ten or fewer (monitoring), or with the first plausible one (engineer). *App:* a number is
   not a reason (*solver* 16). **Keep the app.** In the skill, too, "few solutions" is not the goal (engineer, Stopping conditions); its
   coordinator does it all the same.
9. **Words for certainty.** *Skill:* posterior and high/medium/low. *App* (D-10): no percentages, because they share out 100 % among the candidates
   present even if the right one is missing. **Keep the app.** The mean deviation is a smaller case of the same: the skill gives it no verdict at all,
   because a quarter of the right answers lay beyond its old line; the app objects beyond the value 95 % of right structures stay below
   (`checks.rs:583`, `usual.py`). That line was measured and depends on the size; the skill's reason does not hold against it.
10. **Recognising the compound.** *Skill* (0.3.6, decision of the maintainer): no names, no classes, no guess, not even in notes. *App* (*solver* 21–22):
    an idea to be tested; say so openly. *Reasons:* the skill wants no steering; the app wants a person to be able to see that there may have
    been some. **Keep the openness, add the ban on classes and names as arguments**. A ban on mentioning it would hide the one thing a reader
    has to know. This departs from a decision of the maintainer for the skill and was named to them with 0.1.4.
11. **Parts of the skeleton as a condition.** *Skill:* no ring drawn in, but a fragment from a database in every search. *App:* neither; for very
    symmetric molecules its documents advise to enter a part of the skeleton (`docs/dev/lsd-behaviour.md`, Symmetric molecules). **Neither by
    default; as a last resort and named in `open`**.
12. **What can be resolved.** *Skill:* one data point of the processed spectrum (chemist, Close Carbons), elsewhere 3 ppm. *App*
    (`propose/evidence.rs:311`): the resolution really measured, from the raw data. **Keep the app**: zero filling adds points, not resolution.
