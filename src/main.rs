#![feature(const_trait_impl)]
#![feature(const_cmp)]
#![feature(macro_metavar_expr_concat)]
#![feature(fn_traits)]
#![allow(unused)]

use crate::core::{
    Commands, Game, Res, System, SystemArg, SystemArgsTuple, SystemResult, run_game,
};
use log::LevelFilter;
use macroquad::{color::*, shapes::draw_rectangle, window::clear_background};
use std::{mem, ops::Deref};

mod core;

#[macroquad::main("astroleak")]
async fn main() {
    stop_log::init(None, LevelFilter::Info);
    run_game(
        |_: &mut Game| (),
        || {
            clear_background(BEIGE);
            draw_rectangle(0., 0., 20., 20., RED);
        },
    )
    .await;
}
