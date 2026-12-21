use vstd::prelude::*;

verus! {
fn lone_limit(own:u32,other:u32,k:u32,enemy_k:u32,road:bool) -> /*@*/(n: /*@*/u32/*@*/)/*@*/
    //@{
    requires k <= own, enemy_k <= other,
    ensures
        n == 0 || n == 5 || n == 15,
        (n == 5) == (other == 1 && enemy_k == 1 && k > 0 && (own <= 2 || (own == 3 && road))),
        (n == 15) == (other == 1 && enemy_k == 1 && k >= 3 && (own > 3 || !road)),
    //@}
{
    if other != 1 || enemy_k != 1 || k == 0 {0}
    else if own <= 2 || (own == 3 && road) {5}
    else if k >= 3 {15}
    else {0}
}

fn unchanged_limit(total:u32, plies:usize) -> /*@*/(draw: /*@*/bool/*@*/)/*@*/
    //@{
    ensures draw == ((4 <= total && total <= 5 && plies / 2 >= 30)
                 || (6 <= total && total <= 7 && plies / 2 >= 60)),
    //@}
{
    ((total == 4 || total == 5) && plies >= 60) ||
    ((total == 6 || total == 7) && plies >= 120)
}
} // verus!
