pub mod adapters;
pub mod config;
pub mod diagnostics;
pub mod dmx;
pub mod manager;
pub mod safety;
pub mod template;

pub use adapters::companion::{CompanionStatePayload, build_companion_payload};
pub use adapters::gpio_relay::{SerialPortSummary, list_serial_ports};
pub use adapters::midi::{MidiDeviceInventory, list_midi_devices};
pub use config::*;
pub use diagnostics::*;
pub use dmx::*;
pub use manager::*;
pub use safety::*;
pub use template::*;
