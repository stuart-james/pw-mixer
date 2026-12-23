mod pw_mixer;
mod shell;

use pw_mixer::{MixerEvent, PwBackendEvent, PwCommand, run};

use pipewire::{self as pw};
use std::cell::Cell;
use std::io::{self, Write, stdout};
use std::sync::mpsc::{self, channel};
use std::thread;
use std::time::Duration;

fn main() {
    let (pw_tx, pw_rx) = pw::channel::channel::<PwBackendEvent>();
    let (tx, rx) = channel();
    let backend_sender = pw_tx.clone();
    _ = thread::spawn(|| {
        run(pw_rx, backend_sender, tx).expect("thread to start");
    });
    run_pw_shell(rx, pw_tx);
    //    for msg in  rx.iter() {
    //    if let MixerEvent::VolumeChanged(vol) = msg {
    //      println!("Volume ({})\n{}", vol.0, vol.1)
    //    }
    //  }
}

pub fn run_pw_shell(rx: mpsc::Receiver<MixerEvent>, pw_tx: pw::channel::Sender<PwBackendEvent>) {
    let mut seq = 1000;
    loop {
        print!("> ");
        stdout().flush().unwrap();
        let mut input = String::new();
        io::stdin()
            .read_line(&mut input)
            .expect("Failed to read line");

        let cmd = match shell::parse_input(input, seq) {
            Ok((cmd, next_seq)) => {
                seq = next_seq;
                cmd
            }
            Err(e) => {
                eprintln!("{}", e);
                continue;
            }
        };
        match cmd {
            shell::ShellCommand::Help => {
                println!("{}", shell::help_text());
            }
            shell::ShellCommand::SupportedSoon(text) => {
                println!("{}", text);
            }
            shell::ShellCommand::PwCommand(cmd) => {
                _ = pw_tx.send(PwBackendEvent::Command(cmd.clone()));
                match &cmd {
                    PwCommand::ListNodes(seq) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::ListNodesResp(recv_seq, nodes) = resp
                                && &recv_seq == seq
                            {
                                let nodes_iter = nodes.0.iter();
                                for (i, node) in nodes_iter.enumerate() {
                                    println!("{i}: Node ({})", node.proxy_id);
                                    if let Some(info) = &node.info {
                                        println!("{}", info);
                                    }
                                    if let Some(props) = &node.volume {
                                        println!(" {}", props);
                                    }
                                }
                                break;
                            }
                        }
                    }
                    PwCommand::GetVolume(id) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::GetVolumeResp(msg) = resp
                                && id == &msg.0
                            {
                                if let Some(vol) = msg.1 {
                                    println!("Volume for ({})\n{}\n", id, vol)
                                } else {
                                    println!("Could not find volume for id {}", id);
                                }
                                break;
                            }
                        }
                    }
                    PwCommand::ListDevices(seq) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::ListDevicesResp(recv_seq, devices) = resp
                                && &recv_seq == seq
                            {
                                for device in devices.0.iter() {
                                    println!("Device ({})", device.id);
                                    println!(" Id: {}", device.id);
                                    if let Some(name) = &device.name {
                                        println!(" Name: {}", name)
                                    }
                                    if let Some(desc) = &device.description {
                                        println!(" Description: {}", desc);
                                    }
                                }
                                break;
                            }
                        }
                    }
                    PwCommand::GetDeviceRoutes(id) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::GetDeviceRoutesResp(routes_resp) = resp
                                && &routes_resp.0 == id
                                && let Some(routes) = routes_resp.1
                            {
                                println!("Device ({})", routes_resp.0);
                                for route in routes {
                                    println!(
                                        "-Route ({})\n{}",
                                        route
                                            .index
                                            .map(|ind| ind.to_string())
                                            .unwrap_or("[unknown index]".into()),
                                        route
                                    );
                                }
                                break;
                            }
                        }
                    }
                    PwCommand::Graph(seq) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::GraphResp(recv_seq, graph) = resp
                                && &recv_seq == seq
                            {
                                for (dev, nodes) in graph.0 {
                                    println!(
                                        "Device {} ({})",
                                        dev.description.unwrap_or("[unknown name]".into()),
                                        dev.id
                                    );

                                    for node in nodes {
                                        let node_name = node
                                            .info
                                            .and_then(|info| info.node_nick)
                                            .unwrap_or("[unknown name]".into());
                                        println!();
                                        println!("\t Node {} ({})", node_name, node.proxy_id)
                                    }
                                }
                            }
                        }
                    }
                    PwCommand::SetVolume(id, _) => {
                        while let Ok(resp) = rx.recv_timeout(Duration::from_millis(200)) {
                            if let MixerEvent::SetVolumeResp(set_vol_resp) = resp
                                && &set_vol_resp.0 == id
                            {
                                if let Err(err) = set_vol_resp.1 {
                                    println!("{:?}", err)
                                } else {
                                    println!("OK");
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
