#![cfg(test)]

use crate::core::{Commands, Game, Res, System, SystemResult, run_game_sync};
use std::{cell::RefCell, ops::Deref, rc::Rc};

enum State {
    Event1,
    Initialization,
    Event2,
    Event3,
    Finish,
}

struct Group;

struct Init;
struct Event(i32);

#[derive(Eq, PartialEq, Debug)]
enum Record {
    Init,
    Event(i32, i32),
}

type Records = Rc<RefCell<Vec<Record>>>;

fn init_system(_: &Init, mut cmd: Commands, mut records: Res<Records>) -> SystemResult {
    records.borrow_mut().push(Record::Init);
    cmd.module(|game: &mut Game| {
        game.enable_group(Group)
            .add_system(
                10,
                (|event: &Event, mut cmd: Commands, mut records: Res<Records>| {
                    cmd.disable_group(Group);
                    records.borrow_mut().push(Record::Event(10, event.0));
                    Ok(())
                })
                .with_group(Group),
            )
            .add_system(
                -10,
                (|event: &Event, mut records: Res<Records>| {
                    records.borrow_mut().push(Record::Event(-10, event.0));
                    Ok(())
                })
                .with_group(Group),
            );
    });
    Ok(())
}

#[test]
fn systems() {
    let records = Records::default();

    run_game_sync(
        |game: &mut Game| {
            game.add_resource(records.clone())
                .add_resource(State::Event1)
                .add_system(0, init_system)
                .add_system(0, |event: &Event, mut records: Res<Records>| {
                    records.borrow_mut().push(Record::Event(0, event.0));
                    Ok(())
                });
        },
        |mut cmd: Commands, mut state: Res<State>, records: Res<Records>| -> SystemResult {
            use State::*;
            *state = match *state {
                Event1 => {
                    cmd.event(Event(1));
                    Initialization
                }
                Initialization => {
                    cmd.event(Init);
                    Event2
                }
                Event2 => {
                    cmd.event(Event(2));
                    Event3
                }
                Event3 => {
                    cmd.event(Event(3));
                    cmd.shutdown();
                    Finish
                }
                Finish => {
                    panic!("execution after shutdown!");
                }
            };
            Ok(())
        },
    );

    assert_eq!(
        records.borrow().as_slice(),
        &[
            Record::Event(0, 1),
            Record::Init,
            Record::Event(-10, 2),
            Record::Event(0, 2),
            Record::Event(10, 2),
            Record::Event(0, 3)
        ]
    );
}
