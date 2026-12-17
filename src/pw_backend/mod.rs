pub mod backend;
pub mod event;
pub mod object;
pub mod volume;
pub use backend::{MixerBackend, MsgFromBackend, MsgToBackend};
use pipewire::{self as pw, channel};
use std::{cell::RefCell, rc::Rc, sync::mpsc::Sender as SenderStd};

pub fn run(
    pw_rx: channel::Receiver<backend::MsgToBackend>,
    pw_tx: channel::Sender<MsgToBackend>,
    tx: SenderStd<MsgFromBackend>,
) -> Result<(), pw::Error> {
    let main_loop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main_loop, None)?;
    let core = context.connect_rc(None)?;
    let registry = core.get_registry_rc()?;
    let main_loop_weak = main_loop.downgrade();

    let registry_weak = registry.downgrade();
    let backend = Rc::new(RefCell::new(MixerBackend::new(pw_tx, tx, registry_weak)));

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
