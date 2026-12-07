#![feature(const_trait_impl)]
#![feature(const_cmp)]
#![feature(macro_metavar_expr_concat)]
#![allow(future_incompatible)]
#![allow(unused)]

use crate::{
    core::{Commands, Game, run_game},
    render::{Draw, RenderModule},
};
use log::LevelFilter;
use macroquad::{color::*, shapes::draw_rectangle, window::clear_background};

mod core;
mod render;

struct Update;

#[macroquad::main("astroleak")]
async fn main() {
    stop_log::init(None, LevelFilter::Info);
    run_game(
        |game: &mut Game| {
            game.add_module(RenderModule);
        },
        |mut cmd: Commands| {
            cmd.event(Update);
            cmd.command(render::do_draw);
        },
    )
    .await;
}
