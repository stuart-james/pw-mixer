
pub struct SpaProp(pub u32);

impl SpaProp {
    pub const CHANNEL_MAP: Self = Self(libspa::sys::SPA_PROP_channelMap);
    pub const CHANNEL_VOLUMES: Self = Self(libspa::sys::SPA_PROP_channelVolumes);
    pub const MONITOR_VOLUMES: Self = Self(libspa::sys::SPA_PROP_monitorVolumes);
    pub const VOLUME: Self = Self(libspa::sys::SPA_PROP_volume);
    pub const MUTE: Self = Self(libspa::sys::SPA_PROP_mute);
    // pub const SOFT_MUTE: Self = Self(libspa::sys::SPA_PROP_softMute);
    pub fn as_raw(&self) -> u32 {
        self.0
    }
}
