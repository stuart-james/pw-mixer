mod backend;
mod device;
mod error;
pub mod event;
mod metadata;
mod mixer;
mod node;
mod object_manager;
mod pod;
mod volume;

use pipewire::{self as pw, channel::{Receiver, Sender}};
use std::{cell::RefCell, rc::Rc, sync::mpsc};

pub use event::{MixerCommand as MixerMsgTo, MixerEvent as MixerMsgFrom, PwBackendEvent};
pub use volume::VolumeProps;

pub fn mixer_cmd(cmd: MixerMsgTo) -> PwBackendEvent {
    PwBackendEvent::Command(cmd)
}

pub fn pw_channel() -> (Sender<PwBackendEvent>, Receiver<PwBackendEvent>) {
  pw::channel::channel()
}

pub fn start_mixer_backend(
    pw_rx: pw::channel::Receiver<event::PwBackendEvent>,
    pw_tx: pw::channel::Sender<event::PwBackendEvent>,
    tx: mpsc::Sender<event::MixerEvent>,
) -> Result<(), pw::Error> {
    let main_loop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main_loop, None)?;
    let core = context.connect_rc(None)?;

    let registry = core.get_registry_rc()?;
    let main_loop_weak = main_loop.downgrade();
    let backend = Rc::new(RefCell::new(backend::Backend::new(
        registry.clone(),
        pw_tx,
        tx,
    )));

    let _listener = core
        .add_listener_local()
        .done(|_id, _seq| {
            // TODO
        })
        .error(move |id, seq, res, message| {
            eprintln!("error id:{} seq:{} res:{}: {}", id, seq, res, message);
            if id == 0
                && let Some(main_loop) = main_loop_weak.upgrade()
            {
                main_loop.quit();
            }
        })
        .register();

    let backend_weak = Rc::downgrade(&backend);
    let _listener = registry
        .add_listener_local()
        .global(move |global| {
            let backend = backend_weak.upgrade().unwrap();
            _ = backend.borrow_mut().handle_global(global);
        })
        .register();

    let backend_weak = Rc::downgrade(&backend);
    let _channel_listener = pw_rx.attach(main_loop.loop_(), move |evt| {
        let backend = backend_weak.upgrade().unwrap();
        backend.borrow_mut().handle_event(evt);
    });

    main_loop.run();

    Ok(())
}
pub type MixerBackendTx = Sender<PwBackendEvent>;
pub type MixerBackendRx = Receiver<PwBackendEvent>;

