#![feature(const_trait_impl)]
#![feature(const_cmp)]
#![feature(macro_metavar_expr_concat)]
#![allow(future_incompatible)]
#![allow(dead_code)]

use crate::client::run_game_client;
use log::LevelFilter;

mod client;
mod core;
mod input;
mod render;

fn main() {
    stop_log::init(None, LevelFilter::Info);
    run_game_client();
}
