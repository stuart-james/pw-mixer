use super::pw_mixer::{PwCommand, VolumeProps};

pub enum ShellCommand {
    PwCommand(PwCommand),
    Help,
    SupportedSoon(String),
}

#[derive(Debug)]
enum Param {
    ChannelVolume(f32, f32),
    Volume(f32),
    Muted(bool),
}

pub fn help_text<'a>() -> &'a str {
    concat!(
        "Usage: <cmd> [...args]\n",
        "Commands:\n",
        "  ls, list   Node | Device | Metadata\n",
        "  get-node   <id>\n",
        "  set-param  <id> [channel-volume=<float>,<float>] [volume=<float>] [mute=<1|2>]\n",
        "  get-volume <id>\n",
        "  get-routes <id>\n",
    )
}

///  <command> [...args]
///  ls  DefaultSink | DefaultSource | Nodes
///  set-param [channel-volume=float,float]  [volume=float] [mute=1|0]
pub fn parse_input(inp: String, seq: u32) -> Result<(ShellCommand, u32), String> {
    let mut parts = inp.split_whitespace().peekable();
    let cmd = parts.next().ok_or("Command is required")?;

    use PwCommand as PWC;
    use ShellCommand as SC;

    match cmd {
        "help" => Ok((ShellCommand::Help, seq)),
        "ls" | "list" => {
            let arg = parts
                .next()
                .ok_or("List requires an argument: 'DefaultSink' 'DefaultSource' 'Node'")?;
            match arg {
                "Metadata" => Ok((
                    SC::SupportedSoon("list Metadata will be supported soon".into()),
                    seq,
                )),
                "Node" => Ok((SC::PwCommand(PWC::ListNodes(seq + 1)), seq + 1)),
                "Device" => Ok((SC::PwCommand(PWC::ListDevices(seq + 1)), seq + 1)),
                _ => Err(format!("Unexpected list argument {arg}")),
            }
        }
        "set-param" | "set" => {
            let id = parts
                .next()
                .ok_or(String::from("Invalid id"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse ID {}", e))?;

            let mut props = VolumeProps {
                mute: None,
                monitor_mute: None,
                monitor_volumes: None,
                channel_map: None,
                channel_volumes: None,
                volume: None,
            };

            for part in parts {
                let param = parse_param_arg(part)?;
                match param {
                    Param::ChannelVolume(l, r) => {
                        props.channel_volumes = Some([l, r].into());
                    }
                    Param::Volume(v) => props.volume = Some(v),
                    Param::Muted(m) => {
                        props.mute = Some(m);
                    }
                }
            }
            Ok((SC::PwCommand(PWC::SetVolume(id, props)), seq))
        }
        "get-volume" => {
            let id = parts
                .next()
                .ok_or(String::from("node command requires Node ID"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse node command argument Node ID {}", e))?;
            Ok((SC::PwCommand(PWC::GetVolume(id)), seq))
        }
        "get-routes" => {
            let id = parts
                .next()
                .ok_or(String::from("node command requires Node ID"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse node command argument Node ID {}", e))?;
            Ok((SC::PwCommand(PWC::GetDeviceRoutes(id)), seq))
        }
        "get-node" => {
            let id = parts
                .next()
                .ok_or(String::from("node command requires Node ID"))?
                .parse::<u32>()
                .map_err(|e| format!("Unable to parse node command argument Node ID {}", e))?;
            Ok((SC::PwCommand(PWC::GetNode(id)), seq))
        }
        "graph" => Ok((SC::PwCommand(PWC::Graph(seq + 1)), seq + 1)),
        _ => Err(format!("Invalid command {cmd}")),
    }
}

fn parse_param_arg(inp: &str) -> Result<Param, String> {
    let mut prop = String::new();
    let mut value = String::new();
    let mut value2 = String::new();

    let mut i = 0;
    let mut curr: &mut String = &mut prop;

    while i < inp.len() {
        let st = inp.get(i..i + 1).unwrap();
        if st == "=" {
            curr = &mut value;
        } else if st == "," {
            curr = &mut value2
        } else if st != "'" || st != "\"" {
            curr.push_str(st);
        }
        i += 1;
    }

    if prop == "channel-volume" {
        let ch = value.parse::<f32>();
        let ch2 = value2.parse::<f32>();
        if let Ok(ch) = ch {
            Ok(Param::ChannelVolume(ch, ch2.unwrap_or(ch)))
        } else {
            Err("Unable to parse channel volume arg".into())
        }
    } else if prop == "volume" {
        if let Ok(vol) = value.parse::<f32>() {
            Ok(Param::Volume(vol))
        } else {
            Err("Unable to parse channel-volume arg".into())
        }
    } else if prop == "mute" {
        match value.parse::<u32>() {
            Ok(0) => Ok(Param::Muted(false)),
            Ok(1) => Ok(Param::Muted(true)),
            Ok(_) => Err("Invalid muted arg".into()),
            Err(_) => Err("Unable to parse channel-volume arg".into()),
        }
    } else {
        Err(format!("Invalid set-param  argument {inp}"))
    }
}
