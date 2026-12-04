extern crate libpulse_binding as pulse;

use pulse::callbacks::ListResult;
use pulse::context::subscribe::{Facility, InterestMaskSet, Operation};
use pulse::context::{Context, FlagSet, introspect};

use pulse::mainloop::standard::IterateResult;
use pulse::mainloop::standard::Mainloop;
use pulse::proplist::Proplist;
use std::cell::Cell;
use std::rc::Rc;

fn pulse_main() {
    let mut proplist = Proplist::new().unwrap();
    proplist
        .set_str(pulse::proplist::properties::APPLICATION_NAME, "FooApp")
        .unwrap();

    let mut mainloop = Mainloop::new().expect("Failed to create mainloop");

    let mut context = Context::new_with_proplist(&mainloop, "FooAppContext", &proplist)
        .expect("Failed to create new context");

    context
        .connect(None, FlagSet::NOFLAGS, None)
        .expect("Err connecting to context!");

    loop {
        match mainloop.iterate(false) {
            IterateResult::Quit(_) | IterateResult::Err(_) => {
                eprintln!("Iterate state was not success, quitting...");
                return;
            }
            IterateResult::Success(_) => {}
        }
        match context.get_state() {
            pulse::context::State::Ready => {
                println!("Context ready");
                break;
            }
            pulse::context::State::Failed | pulse::context::State::Terminated => {
                eprintln!("Context state failed/terminated, quitting...");
                return;
            }
            _ => {}
        }
    }
    context.subscribe(
        InterestMaskSet::SINK
            .union(InterestMaskSet::SOURCE)
            .union(InterestMaskSet::SERVER),
        |success| {
            if !success {
                eprint!("PulseAudio subscription failed");
            }
        },
    );

    let state_change: Rc<Cell<Option<(Option<Facility>, Option<Operation>, u32)>>> =
        Rc::new(Cell::new(None));
    let state_change_cb = state_change.clone();

    context.set_subscribe_callback(Some(Box::new(move |facility, operation, index| {
        state_change_cb.set(Some((facility, operation, index)))
    })));

    loop {
        match mainloop.iterate(false) {
            IterateResult::Success(_) => {}
            IterateResult::Err(err) => {
                eprintln!("error: {}", err);
                return;
            }
            IterateResult::Quit(_) => {
                println!("Quitting");
                return;
            }
        }
        if let Some(state) = state_change.replace(None) {
            match state {
                (Some(Facility::Source), Some(Operation::New), index) => {
                    println!("New source {index}");
                    context
                        .introspect()
                        .get_source_info_by_index(index, |result| {
                            if let ListResult::Item(item) = result {
                                println!("new source {}", item.description.as_ref().unwrap())
                            }
                        });
                }
                (Some(Facility::Source), Some(Operation::Changed), index) => {
                    println!("Source changed {index}");
                    context
                        .introspect()
                        .get_source_info_by_index(index, |result| {
                            if let ListResult::Item(item) = result {
                                println!(
                                    "source changed: {}",
                                    item.monitor_of_sink.as_ref().unwrap()
                                )
                            }
                        });
                }
                (Some(Facility::Source), Some(Operation::Removed), index) => {
                    println!("Source removed {index}");
                }
                (Some(Facility::Server), Some(Operation::Changed), _) => {
                    println!("Server configuration changed");
                }
                (Some(Facility::Sink), Some(Operation::Changed), index) => {
                    println!("Sink {index} changed");
                    context
                        .introspect()
                        .get_sink_info_by_index(index, |result| match result {
                            ListResult::Item(item) => {
                                println!(
                                    "{} volume change: {}",
                                    item.description.as_ref().unwrap(),
                                    item.volume.avg()
                                )
                            }
                            ListResult::End => {
                                println!("list result end")
                            }
                            ListResult::Error => {
                                eprintln!("List result error!")
                            }
                        });
                }
                (Some(Facility::Sink), Some(Operation::New), index) => {
                    println!("Sink {index} appeared");
                }
                (Some(Facility::Sink), Some(Operation::Removed), index) => {
                    println!("Sink {index} disappeared");
                }
                _ => {}
            }
        }
    }
}



