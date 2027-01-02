//! Metadata traits implemented by typed channel configuration structs.

/// Static metadata describing a configurable messaging channel.
pub trait ChannelConfig {
    /// Human-readable channel display name.
    fn name() -> &'static str;
    /// Short description of the channel configuration surface.
    fn desc() -> &'static str;
}

/// Object-safe runtime handle exposing channel configuration metadata.
pub trait ConfigHandle {
    /// Return the human-readable channel name.
    fn name(&self) -> &'static str;
    /// Return a short description of the channel.
    fn desc(&self) -> &'static str;
}
