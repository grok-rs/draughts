//! Every move of a position with its outcome by the tables, offline: to see what a won ending asks for.
//!
//!     probe --tables DIR FEN [FEN ...]
use shashki::Position;
use shashki::Tables;

fn main() {
    let mut a = std::env::args().skip(1);
    assert_eq!(a.next().as_deref(), Some("--tables"), "usage: probe --tables DIR FEN [FEN ...]");
    let tables = Tables::open(a.next().expect("tables")).expect("tables");
    for fen in a {
        let p: Position = fen.parse().expect("FEN");
        println!("{p}: {:?}", tables.outcome(&p));
        for m in p.legal_moves() {
            println!("    {:8} {:?}", p.move_text(m), tables.outcome(&p.make(m)));
        }
    }
}
