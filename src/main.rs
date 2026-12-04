#![feature(const_trait_impl)]
#![feature(const_cmp)]
#![feature(macro_metavar_expr_concat)]
#![allow(unused)]

use crate::core::{Game, SystemResult, run_game};

mod core;

fn main() {
    run_game(
        |_: &mut Game| {},
        || -> SystemResult {
            println!("Hello!");
            Ok(())
        },
    );
}
