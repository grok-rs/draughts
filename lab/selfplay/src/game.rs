//! One game of `selfplay generate`: how it opens, the moves, and what it gives.

use crate::boards::{Endings, Part, Random};
use crate::sample::Sample;
use crate::teacher;
use shashki::bitboard::{RANK_1, RANK_8};
use shashki::board::{Board, Color, Position, White};
use shashki::egdb::{Outcome, Tables};
use shashki::engine::{Engine, Info, Limits, Options};
use shashki::movegen::{has_capture, has_quiet};
use shashki::score::is_decisive;
use std::collections::TryReserveError;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Share of games, in 1/16, that start from a random placement.
const PLACEMENT_SHARE: u64 = 3;
/// Scores beyond this all mean "won" to the trainer.
const SCORE_CAP: i32 = 3000;
/// Sizes of the scores that may still turn out drawn or won. A label by 2,000
/// nodes outside of this is nearly as good as one by 20,000.
const DOUBT: Range<i32> = 20..300;
/// After so many openings in a row without a new board of the part there are
/// none left to find.
const MOST_TRIES: u32 = 1_000_000;
/// For the boards of few pieces: searches a game, boards of each, nodes, and
/// the most pieces where they begin.
const SMALL: (usize, usize, u64, u32) = (2, 2, 1000, 12);

/// How games are played, and what is written of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub nodes: u64,
    /// Positions from each search, and about how many nodes for each.
    pub visited: usize,
    pub visited_nodes: u64,
    /// Fewest and most random moves of an opening.
    pub plies: (u64, u64),
    /// The score from which on an opening counts as decided.
    pub level: i32,
    /// With so many pieces or fewer the tables end the game.
    pub tables_end: u32,
    /// Percent of the games that start from an ending.
    pub endings: u64,
    /// In those games: about so many nodes for a visited position in doubt.
    pub ending_doubt: u64,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            nodes: 5000,
            visited: 0,
            visited_nodes: 2000,
            // Fewer than ten random plies lead to so few positions that games repeat.
            plies: (10, 16),
            level: 400,
            tables_end: 0,
            endings: 0,
            ending_doubt: 0,
        }
    }
}

/// One thread of games.
pub struct Player {
    pub rules: Rules,
    /// Positions to start from instead of openings.
    pub starts: Vec<Position>,
    /// The boards this process may open with and take from searches, else all.
    pub part: Option<Arc<Part>>,
    engine: Engine,
    /// Searches the positions visited by `engine`.
    judge: Option<Engine>,
    /// Searches without tables, for `small`.
    bare: Option<Engine>,
    /// Boards of the part that earlier searches of the game visited, for those
    /// that visit too few new ones.
    spare: Vec<Board>,
    endings: Endings,
    /// Whether the last game began with one of `endings`.
    pub from_ending: bool,
    /// Boards of few pieces, solved: those of all games since they were last removed.
    pub small: Vec<Sample>,
}

impl Player {
    pub fn new(rules: &Rules, options: &Options, small: bool) -> Result<Player, TryReserveError> {
        // At 5000 nodes a move, searches get as deep with 128 KiB as with 4 MiB,
        // and what fits into the second-level cache is 5% faster.
        // Where the tables know the result, nothing is searched for: both sides hold it.
        let sized =
            |nodes: u64| Options { hash_kb: (nodes / 40).clamp(128, 4096) as usize, tables_alone: true, ..options.clone() };
        // A second engine, so that the games are the same as without it.
        let judge = (rules.visited > 0).then(|| Engine::new(&sized(rules.visited_nodes.max(rules.ending_doubt))));
        let bare = small.then(|| Engine::new(&Options { tables: None, ..sized(SMALL.2) }));
        Ok(Player {
            rules: rules.clone(),
            starts: Vec::new(),
            part: None,
            engine: Engine::new(&sized(rules.nodes))?,
            judge: judge.transpose()?,
            bare: bare.transpose()?,
            spare: Vec::new(),
            endings: Endings::default(),
            from_ending: false,
            small: Vec::new(),
        })
    }

    /// The first position of the next game.
    fn start(&mut self, random: &mut Random) -> Position {
        // Not even a random number is drawn without the option: the games stay the same.
        let turn = self.rules.endings > 0 && random.below(100) < self.rules.endings;
        let ending = if turn { self.endings.take(random) } else { None };
        self.from_ending = ending.is_some();
        if let Some(board) = ending {
            Position { board, side: Color::White, quiet_plies: 0 }
        } else if self.starts.is_empty() {
            opening(&mut self.engine, &self.rules, self.part.as_deref(), random)
        } else {
            self.starts[random.below(self.starts.len() as u64) as usize]
        }
    }

    /// Some of the positions evaluated since the last call, with scores.
    fn visited(&mut self, random: &mut Random) -> Vec<Sample> {
        let Some(judge) = &mut self.judge else { return Vec::new() };
        let Rules { nodes, visited, visited_nodes, .. } = self.rules;
        let doubt = if self.from_ending { self.rules.ending_doubt } else { 0 };
        // About four times as many as needed, to choose from. Not a divisor of
        // anything, so that the choice does not follow the shape of the tree.
        // A part has few of them, so it looks at all.
        let interval = if self.part.is_some() { 1 } else { (nodes / (4 * visited as u64)) as u32 | 1 };
        let mut boards = self.engine.visited(interval);
        // What `engine` knows of these boards spares 3% of all evaluations, and
        // one memory instead of two an eighth of the misses in the second-level
        // cache. Games take 1 to 2% less time.
        judge.swap_evaluations(&mut self.engine);
        if let Some(part) = &self.part {
            boards.retain(|b| part.has(b));
        }
        let mut samples = Vec::new();
        while samples.len() < visited {
            // Without a part there are no spare ones.
            let from = if boards.is_empty() { &mut self.spare } else { &mut boards };
            if from.is_empty() {
                break;
            }
            let board = from.swap_remove(random.below(from.len() as u64) as usize);
            if self.part.as_ref().is_some_and(|part| !part.take(&board)) {
                continue;
            }
            let info = judged(judge, board, visited_nodes, doubt);
            if info.depth == 0 {
                continue;
            }
            // Not from games that began with an ending: the store would fill up
            // with kings and few pieces that nobody can win with, and the same
            // games would come again and again.
            if self.rules.endings > 0 && !self.from_ending {
                self.endings.keep(board, info.score, random);
            }
            let score = info.score.clamp(-SCORE_CAP, SCORE_CAP) as i16;
            samples.push(Sample { board, score, result: 0, visited: true });
        }
        judge.swap_evaluations(&mut self.engine);
        if self.part.is_some() {
            self.spare.append(&mut boards);
        }
        samples
    }

    /// Forgets what the search of the opening visited.
    fn begin(&mut self, random: &mut Random) {
        if self.part.is_some() {
            // Not used, so they are to stay new.
            self.engine.visited(1);
            self.spare.clear();
        } else {
            // They get scores for nothing. But that takes random numbers, and
            // without it a seed would give other games than before.
            self.visited(random);
        }
        self.engine.new_game();
    }

    /// What an engine without tables asks its network about, seen from some
    /// positions of a game, as far as the tables know the answer.
    fn add_small(&mut self, tables: &Tables, game: &[Position], random: &mut Random) {
        let Some(bare) = &mut self.bare else { return };
        let (searches, count, nodes, pieces) = SMALL;
        let roots: Vec<_> = game.iter().filter(|p| p.board.piece_count() <= pieces && !p.legal_moves().is_empty()).collect();
        for _ in 0..if roots.is_empty() { 0 } else { searches } {
            bare.new_game();
            // What is left of the search before.
            bare.visited(7);
            bare.set_position(*roots[random.below(roots.len() as u64) as usize], &[]);
            bare.swap_evaluations(&mut self.engine);
            bare.go(&Limits::nodes(nodes), |_| {});
            bare.swap_evaluations(&mut self.engine);
            let mut boards = bare.visited(7);
            // The file is one of boards of 2 to 6 pieces (`solved` in collect/store.py), whatever the tables cover.
            boards.retain(|b| tables.covers(b) && b.piece_count() <= 6 && has_quiet::<White>(b));
            for _ in 0..count.min(boards.len()) {
                let board = boards.swap_remove(random.below(boards.len() as u64) as usize);
                self.small.extend(teacher::solved(tables, board));
            }
        }
    }

    /// Plays one game and returns its quiet positions with the result filled in,
    /// and those visited by its searches.
    pub fn play(&mut self, tables: Option<&Tables>, random: &mut Random) -> Vec<Sample> {
        let start = self.start(random);
        self.begin(random);
        let stop = Arc::new(AtomicBool::new(false));
        let limits = Limits { stop: Some(stop.clone()), ..Limits::nodes(self.rules.nodes) };
        let mut moves = Vec::new();
        let mut boards = Vec::new();
        let mut samples: Vec<(Color, Sample)> = Vec::new();
        let mut visited = Vec::new();
        let result = loop {
            self.engine.set_position(start, &moves);
            let p = *self.engine.position();
            let view = own_view(&p);
            let for_white = |own: i8| if p.side == Color::White { own } else { -own };
            let legal = p.legal_moves();
            if legal.is_empty() {
                break for_white(-1);
            }
            boards.push(p);
            let ends = p.board.piece_count() <= self.rules.tables_end;
            if let Some(outcome) = tables.filter(|_| ends).and_then(|t| t.outcome(&p)) {
                break match outcome {
                    Outcome::Draw => 0,
                    Outcome::Win(_) => for_white(1),
                    Outcome::Loss(_) => for_white(-1),
                };
            }
            if shashki::game::draw(&boards).is_some() {
                break 0;
            }
            let capturing = has_capture::<White>(&view);
            let best = if capturing && legal.len() == 1 {
                // Nothing to decide, and positions with captures are not recorded.
                legal[0]
            } else {
                // A proven result does not change with more depth.
                stop.store(false, Relaxed);
                let info = self.engine.go(&limits, |info| stop.store(is_decisive(info.score), Relaxed));
                // Without a finished depth the score means nothing.
                let score = if info.depth > 0 { info.score } else { 0 };
                if !capturing && info.depth > 0 {
                    let score = score.clamp(-SCORE_CAP, SCORE_CAP) as i16;
                    samples.push((p.side, Sample { board: view, score, result: 0, visited: false }));
                }
                let best = info.best().expect("there are legal moves");
                if !is_decisive(score) {
                    visited.extend(self.visited(random));
                }
                best
            };
            moves.push(best);
        };
        if let Some(tables) = tables {
            self.add_small(tables, &boards, random);
        }
        samples
            .into_iter()
            .map(|(side, s)| Sample { result: if side == Color::White { result } else { -result }, ..s })
            .chain(visited)
            .collect()
    }
}

/// The score of a search with `nodes`, or with `doubt` if it needs them. It ends after a depth: with a limit alone a
/// quarter of the nodes, and a seventh of those in doubt, went into a last depth that was not finished.
fn judged(judge: &mut Engine, board: Board, nodes: u64, doubt: u64) -> Info {
    let stop = Arc::new(AtomicBool::new(false));
    // Twice as many, for a depth that takes far longer than those before.
    let limits = Limits { stop: Some(stop.clone()), ..Limits::nodes(nodes.max(doubt).saturating_mul(2)) };
    judge.set_position(Position { board, side: Color::White, quiet_plies: 0 }, &[]);
    judge.go(&limits, |info| {
        let clear = doubt > nodes && info.nodes >= nodes / 2 && !DOUBT.contains(&info.score.abs());
        // No new depth after this. Compared with searches of 200,000 nodes and more, labels are as good as with a limit
        // alone, for 20% fewer nodes, and for 7% fewer in doubt. There 11/20 would be too early.
        let spent = info.nodes >= if doubt > nodes { doubt / 20 * 13 } else { nodes / 20 * 11 };
        stop.store(clear || spent || is_decisive(info.score), Relaxed);
    })
}

/// A starting position that is neither finished nor decided. With a part it is
/// one of its boards, and surely the first position written of its game, so
/// that a later process knows it from the file.
fn opening(engine: &mut Engine, rules: &Rules, part: Option<&Part>, random: &mut Random) -> Position {
    let placed = |random: &mut Random| random.below(16) < PLACEMENT_SHARE;
    // Placements are level more often. With a small `level` they would take
    // over, so with a part their share is one of the games, not of the tries.
    let fixed = part.map(|_| placed(random));
    let mut tries = 0;
    loop {
        let p = if fixed.unwrap_or_else(|| placed(random)) { placement(random) } else { random_moves(rules.plies, random) };
        if p.legal_moves().is_empty() {
            continue;
        }
        if let Some(part) = part {
            let view = own_view(&p);
            let written = !has_capture::<White>(&view) && p.board.piece_count() > rules.tables_end;
            if !written || !part.take(&view) {
                tries += 1;
                assert!(tries < MOST_TRIES, "random moves of {:?} plies lead to no new board of this part", rules.plies);
                continue;
            }
        }
        engine.set_position(p, &[]);
        if engine.go(&Limits::nodes(2000), |_| {}).score.abs() < rules.level {
            return p;
        }
    }
}

fn random_moves((fewest, most): (u64, u64), random: &mut Random) -> Position {
    let mut p = Position::START;
    for _ in 0..fewest + random.below(most - fewest + 1) {
        let moves = p.legal_moves();
        if moves.is_empty() {
            break;
        }
        p = p.make(moves[random.below(moves.len() as u64) as usize]);
    }
    p
}

/// Equal or nearly equal numbers of pieces on random squares, some crowned.
fn placement(random: &mut Random) -> Position {
    let mut b = Board { white: 0, black: 0, kings: 0 };
    let men = 3 + random.below(6) as u32;
    let kings = random.below(5);
    for is_white in [true, false] {
        let count = men + random.below(4).saturating_sub(2) as u32;
        let promotion = if is_white { RANK_8 } else { RANK_1 };
        let mut placed = 0;
        while placed < count {
            let bit = 1u32 << random.below(32);
            if b.occupied() & bit != 0 {
                continue;
            }
            if random.below(16) < kings {
                b.kings |= bit;
            } else if bit & promotion != 0 {
                continue;
            }
            if is_white {
                b.white |= bit
            } else {
                b.black |= bit
            }
            placed += 1;
        }
    }
    let side = if random.below(2) == 0 { Color::White } else { Color::Black };
    Position { board: b, side, quiet_plies: 0 }
}

/// The board with the side to move turned to White.
fn own_view(p: &Position) -> Board {
    if p.side == Color::White { p.board } else { p.board.flipped() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boards::{ENDING_PIECES, ENDING_SCORES};
    use std::collections::HashSet;

    fn player(rules: Rules) -> Player {
        Player::new(&Rules { visited_nodes: 300, ..rules }, &Options::default(), false).unwrap()
    }

    /// The search is deterministic, so a repeated opening is a repeated game.
    #[test]
    fn openings_rarely_repeat() {
        let mut random = Random(9);
        let boards: HashSet<_> = (0..20_000).map(|_| random_moves(Rules::default().plies, &mut random).board).collect();
        assert!(boards.len() > 19_800, "{} of 20000 openings are different", boards.len());
    }

    /// They come on top of the same games, are quiet, and are other positions.
    #[test]
    fn visited_positions_come_on_top() {
        let (mut plain, mut more) =
            (player(Rules { nodes: 1000, ..Rules::default() }), player(Rules { nodes: 1000, visited: 2, ..Rules::default() }));
        let (mut a, mut b) = (Random(11), Random(11));
        let (mut games, mut seen) = (Vec::new(), Vec::new());
        for _ in 0..40 {
            let game = plain.play(None, &mut a);
            let all = more.play(None, &mut b);
            // The choice among the visited uses random numbers of its own game only.
            b = Random(a.0);
            let (visited, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|s| s.visited);
            assert_eq!(rest, game);
            games.extend(game);
            seen.extend(visited);
        }
        assert!(seen.len() > games.len(), "{} {}", seen.len(), games.len());
        assert!(seen.iter().all(|s| s.board.is_valid() && s.result == 0 && !has_capture::<White>(&s.board)));
        // Few of them are positions of a game.
        let boards: HashSet<_> = games.iter().map(|s| s.board).collect();
        assert!(seen.iter().filter(|s| boards.contains(&s.board)).count() * 4 < seen.len());
        // The scores are for the side to move.
        let agree = seen.iter().filter(|s| s.board.white.count_ones() > s.board.black.count_ones() + 1);
        assert!(agree.clone().filter(|s| s.score > 0).count() * 10 > 8 * agree.count());
    }

    /// Labels are from the side to move's view at every ply.
    #[test]
    fn labels_have_the_right_sign() {
        let mut player = player(Rules { nodes: 500, ..Rules::default() });
        let mut random = Random(5);
        let (mut agree, mut disagree) = (0, 0);
        for _ in 0..40 {
            for s in player.play(None, &mut random) {
                assert!(s.board.is_valid() && !has_capture::<White>(&s.board));
                let material = |pieces: u32| (pieces.count_ones() + 2 * (pieces & s.board.kings).count_ones()) as i32;
                let ahead = material(s.board.white) - material(s.board.black);
                if ahead.abs() >= 2 && s.result != 0 {
                    if ahead.signum() == s.result as i32 { agree += 1 } else { disagree += 1 }
                }
            }
        }
        assert!(agree > 5 * disagree, "{agree} {disagree}");
    }

    #[test]
    fn openings_follow_the_rules() {
        let mut engine = Engine::new(&Options { hash_kb: 128, ..Default::default() }).unwrap();
        let mut random = Random(3);
        assert_eq!(random_moves((0, 0), &mut random), Position::START);
        let mut sides = [0; 2];
        for _ in 0..200 {
            // Nothing can be taken in two plies.
            let p = random_moves((1, 2), &mut random);
            assert!(p.board.piece_count() == 24 && p.board != Board::START);
            sides[p.side as usize] += 1;
        }
        assert!(sides[0] > 60 && sides[1] > 60, "{sides:?}");
        let rules = Rules { plies: (12, 20), level: 50, ..Rules::default() };
        for _ in 0..20 {
            let p = opening(&mut engine, &rules, None, &mut random);
            engine.set_position(p, &[]);
            // The memory of the engine differs, so the score may, a little.
            assert!(engine.go(&Limits::nodes(2000), |_| {}).score.abs() < 150);
        }
    }

    /// One move leads to seven boards only: it ends instead of looking for ever.
    #[test]
    #[should_panic(expected = "no new board")]
    fn a_part_without_openings_ends() {
        let mut engine = Engine::new(&Options { hash_kb: 128, ..Default::default() }).unwrap();
        let (part, mut random) = (Part::new(0, 1, 20), Random(3));
        let rules = Rules { plies: (0, 1), ..Rules::default() };
        loop {
            opening(&mut engine, &rules, Some(&part), &mut random);
        }
    }

    /// The boards that games of part `index` of 8 opened with, and those visited.
    /// With endings, some of the games begin where searches have been.
    fn part_games(index: u64, seed: u64, endings: u64, known: &[&str]) -> (Vec<Board>, Vec<Board>) {
        let part = Part::new(index, 8, 24);
        known.iter().for_each(|file| part.learn(file).unwrap());
        let rules = Rules { nodes: 1000, visited: 2, plies: (12, 20), level: 200, endings, ..Rules::default() };
        let mut player = Player { part: Some(Arc::new(part)), ..player(rules) };
        let mut random = Random(seed);
        let (mut openings, mut visited) = (Vec::new(), Vec::new());
        for _ in 0..40 {
            let game = player.play(None, &mut random);
            // It is quiet, so the first position of a game is where it began.
            if player.from_ending {
                assert!(visited.contains(&game[0].board));
            } else {
                openings.push(game[0].board);
            }
            visited.extend(game.iter().filter(|s| s.visited).map(|s| s.board));
        }
        assert!((endings == 0) == (openings.len() == 40));
        (openings, visited)
    }

    /// Nor does a part repeat its own, in games from endings neither.
    #[test]
    fn parts_share_no_boards() {
        for endings in [0, 50] {
            // Even with the same random numbers.
            for index in [3, 4] {
                let (openings, visited) = part_games(index, 7, endings, &[]);
                let part = Part::new(index, 8, 10);
                assert!(openings.iter().chain(&visited).all(|b| part.has(b)));
                let different: HashSet<_> = openings.iter().chain(&visited).collect();
                assert_eq!(different.len(), openings.len() + visited.len());
                // Enough of them are left to choose from.
                assert!(visited.len() > 40 * 20, "{}", visited.len());
            }
        }
    }

    /// A later process goes on where the file of an earlier one ends.
    #[test]
    fn known_boards_are_not_used_again() {
        let boards = |(openings, visited): (Vec<Board>, Vec<Board>)| openings.into_iter().chain(visited);
        let first: HashSet<_> = boards(part_games(3, 7, 30, &[])).collect();
        let path = std::env::temp_dir().join(format!("known-{}.bin", std::process::id()));
        let sample = |&board: &Board| Sample { board, score: 0, result: 0, visited: true };
        std::fs::write(&path, first.iter().flat_map(|b| sample(b).to_bytes()).collect::<Vec<_>>()).unwrap();
        let again = boards(part_games(3, 7, 30, &[path.to_str().unwrap()])).filter(|b| first.contains(b)).count();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(again, 0);
        assert!(boards(part_games(3, 7, 30, &[])).all(|b| first.contains(&b)));
    }

    /// They begin where searches of other games have been, each time elsewhere,
    /// and do not feed the store.
    #[test]
    fn games_start_from_endings() {
        let mut player = player(Rules { nodes: 500, visited: 3, endings: 60, ..Rules::default() });
        let mut random = Random(21);
        let (mut seen, mut starts) = (HashSet::new(), Vec::new());
        for _ in 0..60 {
            let before = player.endings.boards().len();
            let game = player.play(None, &mut random);
            let kept = player.endings.boards();
            if player.from_ending {
                assert_eq!(kept.len(), before - 1);
                let start = game.iter().find(|s| !s.visited).expect("its first position is quiet").board;
                assert!(ENDING_PIECES.contains(&start.piece_count()) && seen.contains(&start));
                starts.push(start);
            } else {
                let fit = |s: &&Sample| {
                    ENDING_SCORES.contains(&i32::from(s.score).abs()) && ENDING_PIECES.contains(&s.board.piece_count())
                };
                assert!(game.iter().filter(|s| s.visited).filter(fit).all(|s| kept.contains(&s.board)));
                seen.extend(kept.iter().copied());
            }
        }
        assert!((20..50).contains(&starts.len()), "{}", starts.len());
        assert!(starts.iter().collect::<HashSet<_>>().len() + 1 >= starts.len());
    }

    /// More nodes only where they are needed, and none for a depth that is not finished.
    #[test]
    fn doubt_takes_more_nodes() {
        let mut engine = Engine::new(&Options { hash_kb: 128, ..Default::default() }).unwrap();
        let mut random = Random(8);
        let (mut long, mut short, mut cut) = (0, 0, 0);
        for _ in 0..400 {
            let board = own_view(&placement(&mut random));
            if has_capture::<White>(&board) || !has_quiet::<White>(&board) {
                continue;
            }
            for (doubt, most, enough) in [(0, 1000, 275), (5000, 10_000, 3250)] {
                engine.new_game();
                let info = judged(&mut engine, board, 500, doubt);
                assert!(info.nodes <= most);
                if info.nodes >= enough {
                    long += (doubt > 0) as u32;
                } else {
                    assert!(is_decisive(info.score) || doubt > 0 && !DOUBT.contains(&info.score.abs()), "{info:?}");
                    short += (doubt > 0) as u32;
                }
                engine.new_game();
                engine.set_position(Position { board, side: Color::White, quiet_plies: 0 }, &[]);
                cut += (engine.go(&Limits::depth(info.depth), |_| {}).nodes != info.nodes) as u32;
            }
        }
        assert!(long > 20 && short > 20 && cut < 5, "{long} {short} {cut}");
    }

    /// Tables of three pieces, and the options of an engine that has them.
    fn with_tables(name: &str, use_them: impl FnOnce(&Tables, Options)) {
        let folder = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        shashki::egdb::build::build(&folder, 3, 2).unwrap();
        let tables = Arc::new(Tables::open(&folder).unwrap());
        use_them(&tables, Options { tables: Some(tables.clone()), ..Default::default() });
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A game ends where the tables begin, with their result.
    #[test]
    fn tables_end_the_game() {
        with_tables("tables-end", |tables, _| {
            let few: Position = "W:WKa1,Ke1:Bh8".parse().unwrap();
            let rules = |tables_end| Rules { nodes: 300, tables_end, ..Rules::default() };
            let (mut on, mut ends) = (player(rules(0)), player(rules(3)));
            let boards = |game: &[Sample]| game.iter().map(|s| s.board).collect::<Vec<_>>();
            let mut ended = 0;
            for seed in 0..60 {
                let long = on.play(Some(tables), &mut Random(seed));
                let short = ends.play(Some(tables), &mut Random(seed));
                // The same game up to there.
                assert!(boards(&long).starts_with(&boards(&short)));
                assert!(short.iter().all(|s| s.board.piece_count() > 3));
                ended += (long.len() > short.len()) as u32;
            }
            assert!(ended > 5, "{ended}");
            // Who wins by the tables also wins the game that is played to its end. The loser takes the last piece before the
            // tables begin in the first and the third game, so there the winner is to move.
            for (fen, result) in
                [("W:Wc1,d2:Bf4,g7", 1), ("W:Wa7,c7:Bh6,g7", 1), ("W:Wa3,a5:Bc7,b8", -1), ("W:We1,d2:Bb2,g5", -1)]
            {
                (on.starts, ends.starts) = (vec![fen.parse().unwrap()], vec![fen.parse().unwrap()]);
                let (long, short) = (on.play(Some(tables), &mut Random(1)), ends.play(Some(tables), &mut Random(1)));
                assert!(long.len() > short.len() && long.iter().zip(&short).all(|(a, b)| a.result == b.result), "{fen}");
                assert_eq!(short[0].result, result, "{fen}");
            }
            ends.starts = vec![few];
            assert!(ends.play(Some(tables), &mut Random(1)).is_empty());
            // An option of its own: with tables alone the game goes on.
            on.starts = vec![few];
            assert!(!on.play(Some(tables), &mut Random(1)).is_empty());
        });
    }

    /// No search goes on from a position that the tables know, so what they know is not among the visited boards.
    #[test]
    fn known_positions_are_not_searched() {
        with_tables("known", |tables, options| {
            let start: Position = "W:WKc1,Kg1:BKa1".parse().unwrap();
            assert_eq!(tables.outcome(&start), Some(Outcome::Draw));
            let mut player = Player::new(&Rules { nodes: 300, visited: 4, ..Rules::default() }, &options, false).unwrap();
            player.starts = vec![start];
            let game = player.play(Some(tables), &mut Random(1));
            assert!(game.len() > 4 && game.iter().all(|s| !s.visited), "{}", game.len());
        });
    }

    /// Boards of few pieces come beside the same games, solved.
    #[test]
    fn small_boards_are_solved() {
        with_tables("small-boards", |tables, _| {
            let rules = Rules { nodes: 400, ..Rules::default() };
            let start: Position = "W:Wc1,Kd2,e3:Bb8,c7,Kh8".parse().unwrap();
            let (mut plain, mut more) = (player(rules.clone()), Player::new(&rules, &Options::default(), true).unwrap());
            (plain.starts, more.starts) = (vec![start], vec![start]);
            let mut random = Random(2);
            for _ in 0..20 {
                let game = plain.play(Some(tables), &mut Random(random.next()));
                assert_eq!(more.play(Some(tables), &mut random), game);
            }
            assert!(plain.small.is_empty());
            assert!(more.small.len() > 20 && more.small.len() <= 80, "{}", more.small.len());
            for s in &more.small {
                let outcome = tables.outcome(&Position { board: s.board, side: Color::White, quiet_plies: 0 });
                let result = match outcome.expect("few pieces") {
                    Outcome::Win(_) => 1,
                    Outcome::Draw => 0,
                    Outcome::Loss(_) => -1,
                };
                assert!(s.result == result && s.score.signum() == i16::from(result) && !s.visited);
                assert!(!has_capture::<White>(&s.board) && s.board.piece_count() <= 3);
            }
            assert!(more.small.iter().any(|s| s.result != 0));
        });
    }
}
