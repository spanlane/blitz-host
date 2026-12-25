//! # blitz-host
//!
//! Canonical facade, CLI, and host control plane for live Blitz desktop applications.
//!
//! Re-exports the core underlying building blocks:
//! - [`protocol`]: Pure typed JSON schemas for Inspect, Act, and Settle
//! - [`client`] / [`transport`]: Unix Domain Socket transport and DebugClient
//! - [`bridge`]: UI-thread DOM inspector and frame synchronization queues
//! - [`host`]: High-level host integration and lifecycle coordinator

pub use blitz_host_bridge as bridge;
pub use blitz_host_protocol as protocol;
pub use blitz_host_transport as client;
pub use blitz_host_transport as transport;

pub mod host;

#[cfg(feature = "dioxus-native")]
pub mod dispatch;

#[cfg(feature = "dioxus-native")]
pub mod dioxus;

#[cfg(feature = "dioxus-native")]
pub use dioxus::BlitzHost;
pub use host::{
    HostControl, ServiceResult, init_default, init_global, init_if_debug, init_if_debug_default,
};

pub use blitz_host_protocol::{
    ActionRequest, ActionResponse, CaptureMetadataResponse, CaptureRequest, CaptureResponse,
    ControlRequest, ControlResponse, HostDescriptor, InspectRequest, InspectResponse, QueryMatch,
    QueryRequest, QueryResponse, ResizeRequest, ResizeResponse, ScrollBlock, SettleRequest,
    SettleResponse,
};
pub use blitz_host_transport::DebugClient;

pub mod prelude {
    pub use crate::client::DebugClient;
    pub use crate::host::{
        HostControl, ServiceResult, init_default, init_global, init_if_debug, init_if_debug_default,
    };
    pub use crate::protocol::{
        ActionRequest, ActionResponse, InspectRequest, InspectResponse, QueryMatch, QueryRequest,
        QueryResponse, ResizeRequest, ResizeResponse, ScrollBlock, SettleRequest, SettleResponse,
    };

    #[cfg(feature = "dioxus-native")]
    pub use crate::dioxus::BlitzHost;
}
