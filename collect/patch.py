"""The change of `selfplay generate` for the big collection: a game ends with the tables' exact result once they cover it."""
def patch(repo):
    f=repo/'lab/selfplay/src/generate.rs'; t=f.read_text()
    for a,b in(('use shashki::egdb::Tables;','use shashki::egdb::{Outcome, Tables};'),('fn play(player: &mut Player, _tables: Option<&Tables>','fn play(player: &mut Player, tables: Option<&Tables>'),
        ('        boards.push(p);\n','        boards.push(p);\n        if let Some(outcome) = tables.and_then(|t| t.outcome(&p)) {\n            break match outcome {\n                Outcome::Draw => 0,\n                Outcome::Win(_) => for_white(1),\n                Outcome::Loss(_) => for_white(-1),\n            };\n        }\n')):
        assert t.count(a)==1,a; t=t.replace(a,b)
    f.write_text(t)
