//! # blitz-host-transport
//!
//! Local Unix domain socket transport, owner-only discovery descriptors, and UI-thread handoff for blitz-host.

pub mod client;
pub mod discovery;
pub mod server;
pub mod waker;

pub use client::DebugClient;
pub use discovery::{
    TargetSelector, descriptor_dir, discover, discover_target, is_reachable, list_hosts,
    read_descriptor, write_descriptor,
};
pub use server::{ControlBridgeRequest, DebugServer};
pub use waker::ServiceWaker;

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_host_protocol::{
        ControlRequest, ControlResponse, InspectRequest, InspectResponse, SemanticNode,
    };
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    #[test]
    fn test_transport_roundtrip_server_client() {
        let (server, rx) = DebugServer::start("test-blitz", "0.1.0").expect("server must start");
        let descriptor = server.descriptor().clone();
        let wake_count = Arc::new(AtomicUsize::new(0));
        server.set_waker({
            let wake_count = wake_count.clone();
            move || {
                wake_count.fetch_add(1, Ordering::SeqCst);
            }
        });

        let server_thread = thread::spawn(move || {
            let req = rx.recv().expect("must receive request");
            match &req.request {
                ControlRequest::Inspect(inspect_req) => {
                    assert_eq!(inspect_req.root_node_id, Some(42));
                    req.respond(ControlResponse::InspectSuccess(InspectResponse {
                        document_id: 1,
                        root_id: 42,
                        node_count: 1,
                        current_frame: Some(10),
                        focused_node_id: None,
                        focused_visible: None,
                        hover_node_id: None,
                        viewport_scroll: None,
                        nodes: vec![SemanticNode {
                            id: 42,
                            parent_id: None,
                            tag: "button".into(),
                            dom_id: Some("test-btn".into()),
                            role: Some("button".into()),
                            text: Some("Click Me".into()),
                            bounds: Some([10.0, 20.0, 100.0, 40.0]),
                            focused: None,
                            focus_visible: None,
                            hovered: None,
                            active: None,
                            scroll_offset: None,
                            children: vec![],
                            attributes: std::collections::BTreeMap::new(),
                        }],
                        message: None,
                    }));
                }
                other => panic!("Unexpected request: {other:?}"),
            }
        });

        let mut client = DebugClient::connect(descriptor).expect("client must connect");
        let resp = client
            .inspect(InspectRequest {
                window_id: None,
                root_node_id: Some(42),
                selector: None,
                target: None,
                max_depth: None,
                include_attributes: false,
            })
            .expect("inspect must succeed");

        assert_eq!(resp.document_id, 1);
        assert_eq!(resp.nodes.len(), 1);
        assert_eq!(resp.nodes[0].tag, "button");
        assert_eq!(resp.nodes[0].dom_id.as_deref(), Some("test-btn"));
        assert_eq!(
            wake_count.load(Ordering::SeqCst),
            1,
            "incoming IPC must wake the UI-thread service path"
        );

        server_thread.join().unwrap();
        server.shutdown();
    }

    #[test]
    fn test_transport_roundtrip_resize_window() {
        use blitz_host_protocol::ResizeResponse;

        let (server, rx) =
            DebugServer::start("test-blitz-resize", "0.1.0").expect("server must start");
        let descriptor = server.descriptor().clone();

        let server_thread = thread::spawn(move || {
            let req = rx.recv().expect("must receive resize request");
            let (width, height) = match &req.request {
                ControlRequest::Resize(resize_req) => {
                    assert_eq!(resize_req.window_id, Some(5));
                    assert_eq!(resize_req.width, 390);
                    assert_eq!(resize_req.height, 844);
                    (resize_req.width, resize_req.height)
                }
                other => panic!("Unexpected request: {other:?}"),
            };
            req.respond(ControlResponse::ResizeSuccess(ResizeResponse {
                success: true,
                logical_width: width,
                logical_height: height,
                physical_width: width * 2,
                physical_height: height * 2,
                scale_factor: 2.0,
                message: Some("resized".into()),
            }));
        });

        let mut client = DebugClient::connect(descriptor).expect("client must connect");
        let resp = client
            .resize_window(Some(5), 390, 844)
            .expect("resize_window must succeed");
        assert!(resp.success);
        assert_eq!(resp.logical_width, 390);
        assert_eq!(resp.logical_height, 844);
        assert_eq!(resp.physical_width, 780);
        assert_eq!(resp.physical_height, 1688);
        assert_eq!(resp.scale_factor, 2.0);

        server_thread.join().unwrap();
        server.shutdown();
    }
}
