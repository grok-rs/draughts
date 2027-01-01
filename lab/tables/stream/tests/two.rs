//! With the four published tables of two pieces: small enough to lie here, and every move from them leads to one of them or ends the game.

use stream::chunk::{Avoided, Chunk, Source};
use stream::draw::{Classes, Pieces};
use stream::random::Random;
use stream::rules::Pos;
use stream::{OPEN, Solved, mark, table, text};

fn solved() -> Solved {
    Solved::open(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tables")).unwrap()
}

/// Every position of two pieces.
fn all(solved: &Solved) -> Vec<Pos> {
    let tables = solved.tables();
    assert!(tables.iter().all(|t| t.check().is_ok()));
    tables.iter().flat_map(|t| (0..t.positions()).map(|i| t.class.position(i, &t.parts))).collect()
}

#[test]
fn every_value_follows_from_the_next_move() {
    let solved = solved();
    let quiet: Vec<Pos> = all(&solved).into_iter().filter(|p| !p.has_capture() && p.has_quiet()).collect();
    assert!(quiet.len() > 2000);
    for p in &quiet {
        assert_eq!(solved.stored(p), solved.one_move_later(p), "{}", text::show(p));
    }
    // All at once as one by one.
    let places: Vec<_> = quiet.iter().map(|p| solved.place(p).unwrap()).collect();
    let mut found = vec![OPEN; places.len()];
    table::values(&places, &mut found);
    for (p, v) in quiet.iter().zip(found) {
        assert_eq!(table::INTERVALS[v as usize], solved.stored(p));
    }
}

#[test]
fn rows_and_marks_agree() {
    let solved = solved();
    let pieces = Pieces::parse("2").unwrap();
    let source = Classes::new(&solved, &pieces, 9, |_, positions| positions).unwrap();
    let none = Avoided::default();
    let mut chunk = Chunk::new(&none);
    let rows = 40_000;
    chunk.begin(rows);
    source.fill(0, &mut chunk);
    let planes = chunk.planes();
    let codes = mark::mark(&solved, planes, rows, 2);
    let mut boards = std::collections::BTreeSet::new();
    for row in 0..rows {
        let record: [u8; 16] = std::array::from_fn(|i| planes[i * rows + row]);
        let p = text::from_record(&record);
        assert!(p.is_valid() && !p.has_capture() && p.has_quiet());
        let (code, result) = match solved.value(&p) {
            (0, 0) => (1, -1),
            (1, 1) => (2, 0),
            (2, 2) => (3, 1),
            other => panic!("{other:?}"),
        };
        assert_eq!((codes[row], record[14] as i8, record[15]), (code, result, 2), "{}", text::show(&p));
        boards.insert(p);
    }
    // All have the same chance, so after many times as many draws hardly one is missing.
    let quiet = all(&solved).iter().filter(|p| !p.has_capture() && p.has_quiet()).count();
    assert!(boards.len() <= quiet && boards.len() > quiet * 99 / 100, "{} of {quiet}", boards.len());
}

/// A file as ours for men only, in which everything is drawn: a single code for all groups, and no bits at all.
#[test]
fn tables_with_more_pieces_and_men_only() {
    let class = stream::class::Class { w: 1, x: 0, b: 9, y: 0 };
    let positions = class.parts()[25];
    let (blocks, groups) = (positions.div_ceil(1 << 16) as usize, positions.div_ceil(1 << 16) as usize);
    let mut file = b"EQB3\x01\0\x09\0".to_vec();
    file.extend(1u32.to_le_bytes());
    file.extend((blocks as u32).to_le_bytes());
    file.resize(32, 0);
    file[16] = 16;
    file.extend([0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 0, 255, 255]);
    file.resize((file.len().next_multiple_of(16) + 16 * blocks + groups).next_multiple_of(8), 0);
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("men");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{class}.eq2")), file).unwrap();

    let published = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tables").into();
    let solved = Solved::open_all(&[published, folder], stream::Memory::Huge, 2).unwrap();
    assert!(solved.tables().len() == 5 && solved.tables()[4].check().is_ok());
    let source = Classes::new(&solved, &Pieces::parse("2:1,10:3").unwrap(), 3, |_, positions| positions).unwrap();
    let none = Avoided::default();
    let mut chunk = Chunk::new(&none);
    chunk.begin(4000);
    source.fill(0, &mut chunk);
    let mut planes = chunk.planes().to_vec();
    let many = (0..4000)
        .filter(|row| {
            planes[14 * 4000 + row] == 0 && planes[4 * 4000 + row].count_ones() + planes[5 * 4000 + row].count_ones() > 1
        })
        .count();
    assert!(many > 2500, "{many}");
    assert!(mark::mark(&solved, &planes, 4000, 1).iter().all(|&code| (1..=3).contains(&code)));
    // With a king there is no table for so many.
    for row in 0..4000 {
        for byte in 0..4 {
            planes[(8 + byte) * 4000 + row] = planes[byte * 4000 + row];
        }
    }
    let boards = |row: usize| (4..8).map(|plane| planes[plane * 4000 + row].count_ones()).sum::<u32>();
    let codes = mark::mark(&solved, &planes, 4000, 1);
    assert!((0..4000).all(|row| (codes[row] == 0) == (boards(row) == 9)));
}

#[test]
fn walks_by_drawn_moves_stay_in_the_tables() {
    let (solved, mut random) = (solved(), Random::new(8));
    for p in all(&solved).iter().step_by(5) {
        let mut p = *p;
        for _ in 0..30 {
            let next = if p.has_capture() { p.some_capture(&mut random) } else { p.some_quiet(&mut random, 0.5) };
            let Some(next) = next else { break };
            assert!(next.is_valid());
            if next.pieces() < 2 {
                break;
            }
            assert!(solved.place(&next).is_some());
            p = next;
        }
    }
}
