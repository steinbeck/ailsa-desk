//! Why does nothing fit? Finds the statements that contradict each other.
//!
//! A set of statements is tested by a search that stops at the first structure. How long that takes depends less on
//! the number of statements than on how close they are to the full problem: in the example of the tests, a run with all
//! correlations but one takes 15 ms, one without any correlation more than a minute. The method is built around that:
//!
//! 1. **One, two or three statements too many.** An engine that can disregard a number of correlations finds all of them that
//!    help in a single run: every structure it lists names the correlations it violates. Everything else (bonds, rules,
//!    fragments, rings) is left out one at a time.
//! 2. **A set that is contradictory in itself.** Statements are taken away from the full problem as long as nothing fits,
//!    in steps that double after success and halve after failure (progression; Marques-Silva, Janota and Belov, CAV 2013).
//!    That takes about one run for each statement at most. QuickXplain (Junker, AAAI 2004) takes fewer if the set is
//!    small and more if it is large, but it starts from few statements, where an engine is slow.
//! 3. **Two atoms read wrongly**, see `exchange.rs`: then all statements may be true.
//! 4. **Whole groups**, last, because by then most answers follow from what is known: a structure found once answers all
//!    later questions about sets of statements it satisfies.

use super::exchange::{Changed, exchanges, single};
use super::{Bench, InsightError, Lab, Obstacle, obstacles};
use crate::check::violated;
use crate::problem::{LinkKind, LinkSpec, Problem, Statement};
use crate::search::{Limits, Outcome, SearchResult, lock};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// More bonds than any molecule has between two atoms.
const ANY_LENGTH: u8 = 99;

#[derive(Debug, Clone)]
pub struct ConflictOptions {
    /// Statements not up for discussion. They count as given; the answers name only others. With everything trusted but a
    /// few weak peaks, the answer says which of these exclude each other.
    pub trusted: Vec<Statement>,
    /// Longest time for a single run. A run cut short is an unknown, never a "nothing fits".
    pub each: Duration,
    /// The same for a single pair of atoms. Most need a few hundredths of a second, and there are many.
    pub each_pair: Duration,
    /// Largest number of runs. Two atoms at a time are 780 for a molecule of forty.
    pub most_runs: usize,
}

impl Default for ConflictOptions {
    fn default() -> Self {
        Self { trusted: Vec::new(), each: Duration::from_secs(4), each_pair: Duration::from_secs(1), most_runs: 1200 }
    }
}

/// Is there a structure for a set of statements?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Answer {
    Fits,
    Nothing,
    Unknown { because: Outcome },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Links,
    Bonds,
    Rules,
    Fragments,
    /// Forbidden ring sizes and Bredt's rule.
    Rings,
    /// Only atoms and formula are left.
    Everything,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupAnswer {
    pub group: Group,
    /// Statements in it.
    pub statements: usize,
    /// Does something fit if the whole group is left out?
    pub without: Answer,
}

/// Findings and whether these are all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed<T> {
    pub list: Vec<T>,
    pub complete: bool,
}

impl<T> Default for Listed<T> {
    fn default() -> Self {
        Self { list: Vec::new(), complete: false }
    }
}

/// Statements that together exclude every structure, whatever the others say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Core {
    pub statements: Vec<Statement>,
    /// None of them can be left out: any smaller part of the set can be satisfied. There may be other such sets, also
    /// smaller ones.
    pub irreducible: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Conflict {
    /// What excludes a solution without any search.
    pub obstacles: Vec<Obstacle>,
    /// The problem as it stands. If something fits, there is no conflict and the rest stays empty.
    pub whole: Option<Answer>,
    /// Statements each of which stands alone against the rest: without it something fits. If there are several, any two
    /// of them exclude each other, given the rest.
    pub singles: Listed<Statement>,
    /// The smallest sets of statements that have to go together; looked for only if no single statement will do. First all
    /// pairs, then, if there is none, all sets of three HMBC links. Sets of three with other statements in them are not
    /// looked for; if there are such statements, the list is not complete.
    pub together: Listed<Vec<Statement>>,
    pub core: Option<Core>,
    /// Pairs of atoms with other hydrogens or another hybridisation that let something fit without giving up a statement.
    pub atoms: Listed<Vec<Changed>>,
    pub groups: Vec<GroupAnswer>,
    pub runs: usize,
    pub seconds: f64,
    /// Everything was answered; `atoms` says so for itself. Otherwise time, runs or patience ended before.
    pub complete: bool,
}

/// Narrows down why a problem has no solution. `report` gets the state after each step.
pub fn conflict(
    lab: &Lab<'_>,
    problem: &Problem,
    options: &ConflictOptions,
    report: &(dyn Fn(&Conflict) + Sync),
) -> Result<Conflict, InsightError> {
    let bench = Bench::open(lab)?;
    let mut found = Conflict { obstacles: obstacles(problem), ..Conflict::default() };
    let tell = |found: &mut Conflict| {
        found.runs = bench.runs();
        found.seconds = bench.started.elapsed().as_secs_f64();
        report(found);
    };
    if found.obstacles.iter().any(|o| matches!(o, Obstacle::UnknownAtom { .. })) {
        found.whole = Some(Answer::Unknown { because: Outcome::Refused });
        tell(&mut found);
        return Ok(found);
    }
    let probe = Probe {
        bench: &bench,
        problem,
        options,
        statements: problem.statements().into_iter().filter(|s| !options.trusted.contains(s)).collect(),
        enough: Mutex::default(),
        too_little: Mutex::default(),
        gave_up: AtomicBool::new(false),
    };
    let whole = probe.ask(&BTreeSet::new(), lab.limits, 4);
    found.whole = Some(whole);
    tell(&mut found);
    if whole == Answer::Fits {
        found.complete = true;
        return Ok(found);
    }
    let mut alone = Listed::default();
    found.singles = probe.singles();
    tell(&mut found);
    if whole == Answer::Nothing {
        // Before what takes long: few runs, and the simplest explanation of all.
        alone = single(&bench, problem, options);
        // The pairs are still to come.
        found.atoms = Listed { list: alone.list.clone(), complete: false };
        tell(&mut found);
        found.core = Some(probe.core());
        tell(&mut found);
    }
    if found.singles.list.is_empty() {
        found.together = probe.pairs(found.core.as_ref());
        if found.together.list.is_empty() {
            found.together = probe.triples();
        }
        tell(&mut found);
    }
    if whole == Answer::Nothing {
        let core = found.core.as_ref().map_or(&[][..], |c| &c.statements);
        found.atoms = exchanges(&bench, problem, core, alone, options);
        tell(&mut found);
    }
    found.groups = probe.groups();
    found.complete = whole == Answer::Nothing
        && found.singles.complete
        && (!found.singles.list.is_empty() || found.together.complete)
        && found.core.as_ref().is_some_and(|c| c.irreducible)
        && !probe.gave_up.load(Ordering::Relaxed);
    tell(&mut found);
    Ok(found)
}

/// Statements by position in [`Probe::statements`].
type Set = BTreeSet<usize>;

struct Probe<'a> {
    bench: &'a Bench<'a>,
    problem: &'a Problem,
    options: &'a ConflictOptions,
    /// Without the trusted ones.
    statements: Vec<Statement>,
    /// Sets that, left out, let something fit; so does every larger set.
    enough: Mutex<Vec<Set>>,
    /// Sets that, left out, change nothing; nor does any smaller set.
    too_little: Mutex<Vec<Set>>,
    /// Some question was not answered.
    gave_up: AtomicBool,
}

impl Probe<'_> {
    fn without(&self, left_out: &Set) -> Problem {
        left_out.iter().filter_map(|i| self.statements.get(*i)).fold(self.problem.clone(), |p, s| p.without(s))
    }

    fn known(&self, left_out: &Set) -> Option<Answer> {
        if lock(&self.enough).iter().any(|s| s.is_subset(left_out)) {
            Some(Answer::Fits)
        } else if lock(&self.too_little).iter().any(|s| s.is_superset(left_out)) {
            Some(Answer::Nothing)
        } else {
            None
        }
    }

    /// Does something fit if these statements are left out? The time for a run is `patience` times the usual one.
    fn ask(&self, left_out: &Set, limits: Limits, patience: u32) -> Answer {
        if let Some(known) = self.known(left_out) {
            return known;
        }
        let problem = self.without(left_out);
        // A few structures more than one cost nothing and answer further questions. If the engine received a weaker
        // statement, the first ones may all be wrong; then more are needed.
        for solutions in [10, 1000, limits.solutions] {
            if self.bench.runs() >= self.options.most_runs {
                self.gave_up.store(true, Ordering::Relaxed);
                return Answer::Unknown { because: Outcome::NotRun };
            }
            let limits = Limits { time: limits.time.min(self.options.each * patience), solutions, ..limits };
            let result = self.bench.search(&problem, limits, true);
            if !result.candidates.is_empty() {
                self.learn(left_out, &result);
                return Answer::Fits;
            }
            match result.outcome {
                Outcome::SolutionLimit if solutions < limits.solutions.max(1001) => {}
                Outcome::NoSolution => {
                    lock(&self.too_little).push(left_out.clone());
                    return Answer::Nothing;
                }
                // No combination of alternatives: nothing can fit either.
                Outcome::Refused if result.combinations.is_empty() => {
                    lock(&self.too_little).push(left_out.clone());
                    return Answer::Nothing;
                }
                because => {
                    self.gave_up.store(true, Ordering::Relaxed);
                    return Answer::Unknown { because };
                }
            }
        }
        self.gave_up.store(true, Ordering::Relaxed);
        Answer::Unknown { because: Outcome::SolutionLimit }
    }

    /// Notes which sets of statements would have been enough to leave out for the structures found.
    fn learn(&self, left_out: &Set, result: &SearchResult) {
        let mut sets: BTreeSet<Set> = BTreeSet::new();
        for structure in result.candidates.iter().flat_map(|c| &c.assignments) {
            if self.problem.long_range > 0 {
                // With a tolerance the statements are not independent of each other.
                sets.insert(left_out.clone());
                break;
            }
            let violated = violated(self.problem, structure);
            // What cannot be checked counts as violated if it was left out.
            let unchecked = |s: &Statement| matches!(s, Statement::Bredt | Statement::Extra);
            sets.insert(
                (0..self.statements.len())
                    .filter(|i| {
                        let s = &self.statements[*i];
                        violated.contains(s) || (unchecked(s) && left_out.contains(i))
                    })
                    .collect(),
            );
        }
        let mut enough = lock(&self.enough);
        for set in sets {
            if !enough.iter().any(|known| known.is_subset(&set)) {
                enough.retain(|known| !set.is_subset(known));
                enough.push(set);
            }
        }
    }

    fn link(&self, statement: usize) -> Option<&LinkSpec> {
        let Some(Statement::Link { id }) = self.statements.get(statement) else { return None };
        self.problem.links.iter().find(|l| l.id == *id)
    }

    /// Links an engine can disregard by itself. Not those with a reach of their own, which the tolerance does not cover,
    /// not those whose proton may be missing, because leaving them out allows further combinations, and not COSY, which
    /// LSD can only take back by giving all of them a longer reach at once; they are few and get a run each.
    fn elastic(&self) -> Set {
        if self.problem.long_range > 0 {
            return Set::new();
        }
        let has_proton = |i: &usize| self.problem.atoms.get(*i).is_some_and(|a| a.hydrogens.iter().all(|h| *h > 0));
        let suits = |l: &LinkSpec| l.kind == LinkKind::Hmbc && l.reach.is_none() && l.b.iter().any(has_proton);
        (0..self.statements.len()).filter(|i| self.link(*i).is_some_and(suits)).collect()
    }

    /// Solutions if any `n` of the elastic links may be disregarded, besides the statements left out. Returns whether
    /// all were found.
    fn disregard(&self, n: u8, elastic: &Set, left_out: &Set, limits: Limits) -> bool {
        let mut problem = self.without(left_out);
        problem.long_range = n;
        problem.long_range_reach = ANY_LENGTH;
        for link in problem.links.iter_mut().filter(|l| l.used && l.reach.is_none()) {
            let free = elastic.iter().any(|i| matches!(&self.statements[*i], Statement::Link { id } if *id == link.id));
            if !free {
                link.reach = Some(link.kind.usual_reach());
            }
        }
        if self.bench.runs() >= self.options.most_runs {
            return false;
        }
        let result =
            self.bench.search(&problem, Limits { time: limits.time.min(self.options.each * 4), ..limits }, false);
        if !result.candidates.is_empty() {
            self.learn(left_out, &result);
        }
        result.outcome.is_complete()
    }

    fn singles(&self) -> Listed<Statement> {
        let elastic = self.elastic();
        let all_links = !elastic.is_empty() && self.disregard(1, &elastic, &Set::new(), self.bench.lab.limits);
        let open: Vec<usize> = (0..self.statements.len()).filter(|i| !(all_links && elastic.contains(i))).collect();
        let answers = self.bench.each(&open, |_, i, limits| self.ask(&Set::from([*i]), limits, 1));
        let list = (0..self.statements.len()).filter(|i| self.known(&Set::from([*i])) == Some(Answer::Fits));
        if all_links {
            // The run was complete: what it did not name does not help. Worth knowing for the steps to come.
            let useless = elastic.iter().filter(|i| self.known(&Set::from([**i])).is_none());
            let useless: Vec<Set> = useless.map(|i| Set::from([*i])).collect();
            lock(&self.too_little).extend(useless);
        }
        Listed {
            list: list.map(|i| self.statements[i].clone()).collect(),
            complete: answers.iter().all(|a| !matches!(a, Answer::Unknown { .. })),
        }
    }

    fn pairs(&self, core: Option<&Core>) -> Listed<Vec<Statement>> {
        let elastic = self.elastic();
        let mut complete = true;
        let mut open: Vec<Set> = Vec::new();
        let rigid: Vec<usize> = (0..self.statements.len()).filter(|i| !elastic.contains(i)).collect();
        if !elastic.is_empty() {
            // Both links, or one link and one other statement.
            let mut tasks: Vec<(u8, Set)> = vec![(2, Set::new())];
            tasks.extend(rigid.iter().map(|i| (1, Set::from([*i]))));
            let done =
                self.bench.each(&tasks, |_, (n, left_out), limits| self.disregard(*n, &elastic, left_out, limits));
            complete = done.iter().all(|d| *d);
        }
        for (k, i) in rigid.iter().enumerate() {
            open.extend(rigid[k + 1..].iter().map(|j| Set::from([*i, *j])));
        }
        // One of the two must come from the contradictory set, or the contradiction stays.
        if let Some(core) = core {
            let core: Set =
                (0..self.statements.len()).filter(|i| core.statements.contains(&self.statements[*i])).collect();
            open.retain(|pair| !pair.is_disjoint(&core));
        }
        let answers = self.bench.each(&open, |_, pair, limits| self.ask(pair, limits, 1));
        complete &= answers.iter().all(|a| !matches!(a, Answer::Unknown { .. }));
        Listed { list: self.enough_of(2), complete }
    }

    fn triples(&self) -> Listed<Vec<Statement>> {
        let elastic = self.elastic();
        let done = elastic.len() > 2 && self.disregard(3, &elastic, &Set::new(), self.bench.lab.limits);
        Listed { list: self.enough_of(3), complete: done && elastic.len() == self.statements.len() }
    }

    /// Sets of this size that are known to be enough.
    fn enough_of(&self, size: usize) -> Vec<Vec<Statement>> {
        let mut sets: Vec<Set> = lock(&self.enough).iter().filter(|s| s.len() == size).cloned().collect();
        sets.sort_unstable();
        sets.iter().map(|s| s.iter().map(|i| self.statements[*i].clone()).collect()).collect()
    }

    /// Takes statements away as long as nothing fits.
    fn core(&self) -> Core {
        let mut left_out = Set::new();
        let mut kept = Vec::new();
        let mut irreducible = true;
        let mut at = 0;
        let mut step = 1;
        while at < self.statements.len() {
            let end = (at + step).min(self.statements.len());
            let more: Set = left_out.iter().copied().chain(at..end).collect();
            match self.ask(&more, self.bench.lab.limits, 1) {
                Answer::Nothing => {
                    left_out = more;
                    at = end;
                    step *= 2;
                }
                _ if end - at > 1 => step = (end - at) / 2,
                answer => {
                    // Needed for the contradiction, or at least not shown to be superfluous.
                    irreducible &= answer == Answer::Fits;
                    kept.push(self.statements[at].clone());
                    at += 1;
                    step = 1;
                }
            }
        }
        Core { statements: kept, irreducible }
    }

    fn groups(&self) -> Vec<GroupAnswer> {
        let of = |s: &Statement| match s {
            Statement::Link { .. } => Some(Group::Links),
            Statement::Bond { .. } => Some(Group::Bonds),
            Statement::Rule { .. } => Some(Group::Rules),
            Statement::Fragment { .. } => Some(Group::Fragments),
            Statement::Ring { .. } | Statement::Bredt => Some(Group::Rings),
            _ => None,
        };
        let kinds = [Group::Links, Group::Bonds, Group::Rules, Group::Fragments, Group::Rings, Group::Everything];
        let sets: Vec<(Group, Set)> = kinds
            .into_iter()
            .map(|group| {
                let member = |i: &usize| group == Group::Everything || of(&self.statements[*i]) == Some(group);
                (group, (0..self.statements.len()).filter(member).collect::<Set>())
            })
            .filter(|(_, set)| !set.is_empty())
            .collect();
        self.bench.each(&sets, |_, (group, set), limits| GroupAnswer {
            group: *group,
            statements: set.len(),
            without: self.ask(set, limits, 1),
        })
    }
}
