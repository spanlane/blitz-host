//! # blitz-host-bridge
//!
//! Runtime host bridge connecting a real running Blitz window and `blitz_dom::BaseDocument`
//! to the blitz-host control plane.

pub mod bridge;
pub mod capture;
pub mod inspect;
pub mod target;

pub use bridge::{HostBridge, ServiceResult};
pub use capture::{capture_document, capture_document_node_png, capture_document_png};
pub use inspect::inspect_document;
pub use target::{query_nodes_in_doc, resolve_target_in_doc};

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_dom::{BaseDocument, DocumentConfig};
    use blitz_host_protocol::InspectRequest;

    #[test]
    fn test_inspect_document_minimal() {
        let doc = BaseDocument::new(DocumentConfig::default());
        let response = inspect_document(&doc, InspectRequest::default());

        assert_eq!(response.document_id, doc.id());
        assert_eq!(response.root_id, doc.root_node().id.as_u64());
        assert!(response.node_count >= 1);
        assert_eq!(response.nodes[0].tag, "#document");
    }

    #[test]
    fn test_bridge_focus_and_set_value_actions() {
        use blitz_host_protocol::{ActionRequest, ControlRequest, ControlResponse};
        use blitz_host_transport::ControlBridgeRequest;
        use std::sync::mpsc::{channel, sync_channel};

        let mut doc = BaseDocument::new(DocumentConfig::default());
        let root_id = doc.root_node().id;

        let (tx, rx) = channel::<ControlBridgeRequest>();
        let mut bridge = HostBridge::new(rx);

        // 1. Send Focus request
        let (focus_resp_tx, focus_resp_rx) = sync_channel(1);
        tx.send(ControlBridgeRequest {
            request: ControlRequest::Act(ActionRequest::Focus {
                window_id: None,
                node_id: Some(root_id.as_u64()),
                selector: None,
                target: None,
                focus_visible: None,
            }),
            reply: focus_resp_tx,
        })
        .unwrap();

        let serviced = bridge.poll_and_service_with(&mut doc, 1, |act, d| match act {
            ActionRequest::Focus { node_id, .. } => {
                let nid = node_id.unwrap();
                d.set_focus_to(blitz_dom::NodeId::from_u64(nid));
                Ok(blitz_host_protocol::ActionResponse {
                    success: true,
                    node_id: nid,
                    handled: None,
                    message: Some("focused".into()),
                })
            }
            _ => Err("unsupported".into()),
        });
        assert_eq!(serviced.responded, 1);
        assert_eq!(serviced.serviced(), 1);
        assert_eq!(serviced.pending_settles, 0);
        assert!(serviced.needs_redraw);
        let resp = focus_resp_rx.recv().unwrap();
        assert!(matches!(resp, ControlResponse::ActionSuccess(_)));

        // 2. Inspect document and verify focused state
        let inspected = inspect_document(&doc, InspectRequest::default());
        assert_eq!(inspected.focused_node_id, Some(root_id.as_u64()));
        assert_eq!(inspected.nodes[0].focused, Some(true));
    }

    #[test]
    fn test_bridge_capture_document() {
        use blitz_host_protocol::{CaptureRequest, ControlRequest, ControlResponse};
        use blitz_host_transport::ControlBridgeRequest;
        use std::sync::mpsc::{channel, sync_channel};

        let mut doc = BaseDocument::new(DocumentConfig::default());

        // Test direct helper
        let (width, height, png_bytes) =
            capture_document_png(&mut doc).expect("capture_document_png must succeed");
        assert!(width > 0 && height > 0);
        assert!(png_bytes.len() > 8);
        assert_eq!(
            &png_bytes[0..4],
            &[0x89, b'P', b'N', b'G'],
            "must start with PNG magic bytes"
        );

        // Test IPC bridge routing for full window capture
        let (tx, rx) = channel::<ControlBridgeRequest>();
        let mut bridge = HostBridge::new(rx);

        let test_output_file = "target/test_bridge_full.png";
        let _ = std::fs::remove_file(test_output_file);

        let (cap_resp_tx, cap_resp_rx) = sync_channel(1);
        tx.send(ControlBridgeRequest {
            request: ControlRequest::Capture(CaptureRequest {
                window_id: None,
                node_id: None,
                selector: None,
                target: None,
                output_path: test_output_file.to_string(),
            }),
            reply: cap_resp_tx,
        })
        .unwrap();

        let serviced = bridge.poll_and_service_with(&mut doc, 1, |_, _| Err("no actions".into()));
        assert_eq!(serviced.responded, 1);
        assert_eq!(serviced.serviced(), 1);
        assert_eq!(serviced.pending_settles, 0);
        assert!(!serviced.needs_redraw);

        let resp = cap_resp_rx.recv().unwrap();
        match resp {
            ControlResponse::CaptureSuccess(cap) => {
                assert!(cap.success);
                assert_eq!(cap.format, "png");
                assert_eq!(cap.file_path, test_output_file);
                assert_eq!(cap.width, width);
                assert_eq!(cap.height, height);
                assert_eq!(cap.node_id, None);
                assert_eq!(cap.bytes, png_bytes.len());
                let disk_bytes = std::fs::read(test_output_file).expect("file must exist on disk");
                assert_eq!(disk_bytes, png_bytes);
            }
            other => panic!("expected CaptureSuccess, got {other:?}"),
        }

        // Test IPC bridge routing for node-level capture (non-existent node should fail gracefully)
        let (node_resp_tx, node_resp_rx) = sync_channel(1);
        tx.send(ControlBridgeRequest {
            request: ControlRequest::Capture(CaptureRequest {
                window_id: None,
                node_id: Some(999999),
                selector: None,
                target: None,
                output_path: "target/test_bridge_nonexistent.png".to_string(),
            }),
            reply: node_resp_tx,
        })
        .unwrap();

        let serviced2 = bridge.poll_and_service_with(&mut doc, 1, |_, _| Err("no actions".into()));
        assert_eq!(serviced2.responded, 1);
        assert_eq!(serviced2.serviced(), 1);
        assert_eq!(serviced2.pending_settles, 0);
        assert!(!serviced2.needs_redraw);

        let resp2 = node_resp_rx.recv().unwrap();
        match resp2 {
            ControlResponse::CaptureSuccess(cap) => {
                assert!(
                    !cap.success,
                    "capture of non-existent node must report failure"
                );
                assert!(cap.message.unwrap().contains("not found in document"));
            }
            other => panic!("expected CaptureSuccess with failure status, got {other:?}"),
        }
    }

    #[test]
    fn test_settle_multi_frame_redraw_chaining() {
        use blitz_host_protocol::{ControlRequest, ControlResponse, SettleRequest};
        use blitz_host_transport::ControlBridgeRequest;
        use std::sync::mpsc::{channel, sync_channel};

        let mut doc = BaseDocument::new(DocumentConfig::default());
        let (tx, rx) = channel::<ControlBridgeRequest>();
        let mut bridge = HostBridge::new(rx);

        let (settle_resp_tx, settle_resp_rx) = sync_channel(1);
        tx.send(ControlBridgeRequest {
            request: ControlRequest::Settle(SettleRequest {
                window_id: None,
                frames: 3,
            }),
            reply: settle_resp_tx,
        })
        .unwrap();

        // Frame 0: Registers the 3-frame settle request (target_frame = 0 + 3 = 3)
        let res0 = bridge.poll_and_service_with(&mut doc, 0, |_, _| Err("no actions".into()));
        assert_eq!(res0.responded, 0);
        assert_eq!(res0.pending_settles, 1);
        assert!(res0.needs_redraw);

        // Frame 1: Returns needs_redraw = true while still awaiting future frames
        let res1 = bridge.poll_and_service_with(&mut doc, 1, |_, _| Err("no actions".into()));
        assert_eq!(res1.responded, 0);
        assert_eq!(res1.pending_settles, 1);
        assert!(res1.needs_redraw);

        // Frame 2: Still returns needs_redraw = true
        let res2 = bridge.poll_and_service_with(&mut doc, 2, |_, _| Err("no actions".into()));
        assert_eq!(res2.responded, 0);
        assert_eq!(res2.pending_settles, 1);
        assert!(res2.needs_redraw);

        // Frame 3: Resolves on frame 3 with responded = 1, pending_settles = 0, needs_redraw = false
        let res3 = bridge.poll_and_service_with(&mut doc, 3, |_, _| Err("no actions".into()));
        assert_eq!(res3.responded, 1);
        assert_eq!(res3.pending_settles, 0);
        assert!(!res3.needs_redraw);

        let resp = settle_resp_rx.recv().unwrap();
        match resp {
            ControlResponse::SettleSuccess(settle) => {
                assert!(settle.settled);
                assert_eq!(settle.frames_waited, 3);
                assert_eq!(settle.current_frame, 3);
            }
            other => panic!("expected SettleSuccess, got {other:?}"),
        }
    }

    #[test]
    fn test_act_triggers_needs_redraw() {
        use blitz_host_protocol::{ActionRequest, ActionResponse, ControlRequest, ControlResponse};
        use blitz_host_transport::ControlBridgeRequest;
        use std::sync::mpsc::{channel, sync_channel};

        let mut doc = BaseDocument::new(DocumentConfig::default());
        let root_id = doc.root_node().id;

        let (tx, rx) = channel::<ControlBridgeRequest>();
        let mut bridge = HostBridge::new(rx);

        let (act_resp_tx, act_resp_rx) = sync_channel(1);
        tx.send(ControlBridgeRequest {
            request: ControlRequest::Act(ActionRequest::Focus {
                window_id: None,
                node_id: Some(root_id.as_u64()),
                selector: None,
                target: None,
                focus_visible: None,
            }),
            reply: act_resp_tx,
        })
        .unwrap();

        let serviced = bridge.poll_and_service_with(&mut doc, 1, |act, d| match act {
            ActionRequest::Focus { node_id, .. } => {
                let nid = node_id.unwrap();
                d.set_focus_to(blitz_dom::NodeId::from_u64(nid));
                Ok(ActionResponse {
                    success: true,
                    node_id: nid,
                    handled: None,
                    message: Some("focused".into()),
                })
            }
            _ => Err("unsupported".into()),
        });

        assert_eq!(serviced.responded, 1);
        assert_eq!(serviced.serviced(), 1);
        assert_eq!(serviced.pending_settles, 0);
        assert!(
            serviced.needs_redraw,
            "Act request must set needs_redraw = true"
        );

        let resp = act_resp_rx.recv().unwrap();
        assert!(matches!(resp, ControlResponse::ActionSuccess(_)));
    }

    #[test]
    fn test_inspect_does_not_need_redraw() {
        use blitz_host_protocol::{ControlRequest, ControlResponse};
        use blitz_host_transport::ControlBridgeRequest;
        use std::sync::mpsc::{channel, sync_channel};

        let mut doc = BaseDocument::new(DocumentConfig::default());
        let (tx, rx) = channel::<ControlBridgeRequest>();
        let mut bridge = HostBridge::new(rx);

        let (inspect_resp_tx, inspect_resp_rx) = sync_channel(1);
        tx.send(ControlBridgeRequest {
            request: ControlRequest::Inspect(InspectRequest::default()),
            reply: inspect_resp_tx,
        })
        .unwrap();

        let serviced = bridge.poll_and_service_with(&mut doc, 1, |_, _| Err("no actions".into()));
        assert_eq!(serviced.responded, 1);
        assert_eq!(serviced.serviced(), 1);
        assert_eq!(serviced.pending_settles, 0);
        assert!(
            !serviced.needs_redraw,
            "Inspect request must not require redraw"
        );

        let resp = inspect_resp_rx.recv().unwrap();
        assert!(matches!(resp, ControlResponse::InspectSuccess(_)));
    }

    #[test]
    fn test_inspect_document_reports_focus_visible_modality() {
        use blitz_dom::{Attribute, FocusOptions, FocusSource, QualName, local_name, ns};

        let mut doc = BaseDocument::new(DocumentConfig::default());
        let root_id = doc.root_node().id;
        let btn_id = {
            let mut mutator = doc.mutate();
            let btn = mutator.create_element(
                QualName::new(None, ns!(html), local_name!("button")),
                vec![Attribute {
                    name: QualName::new(None, ns!(), local_name!("id")),
                    value: "trigger-btn".to_string(),
                }],
            );
            mutator.append_children(root_id, &[btn]);
            btn
        };
        doc.resolve_at_time_origin();

        // 1. Keyboard focus on <button>: focused = Some(true), focus_visible = Some(true)
        assert!(doc.set_focus_to_with_source(btn_id, FocusSource::Keyboard));
        let snap_kb = inspect_document(&doc, InspectRequest::default());
        assert_eq!(snap_kb.focused_node_id, Some(btn_id.as_u64()));
        assert_eq!(snap_kb.focused_visible, Some(true));
        let btn_kb = snap_kb
            .nodes
            .iter()
            .find(|n| n.id == btn_id.as_u64())
            .expect("trigger-btn must exist");
        assert_eq!(btn_kb.focused, Some(true));
        assert_eq!(btn_kb.focus_visible, Some(true));

        // 2. Pointer focus on <button>: focused = Some(true), focus_visible = Some(false)
        doc.clear_focus();
        assert!(doc.set_focus_to_with_source(btn_id, FocusSource::Pointer));
        let snap_ptr = inspect_document(&doc, InspectRequest::default());
        assert_eq!(snap_ptr.focused_node_id, Some(btn_id.as_u64()));
        assert_eq!(snap_ptr.focused_visible, Some(false));
        let btn_ptr = snap_ptr
            .nodes
            .iter()
            .find(|n| n.id == btn_id.as_u64())
            .expect("trigger-btn must exist");
        assert_eq!(btn_ptr.focused, Some(true));
        assert_eq!(btn_ptr.focus_visible, Some(false));

        // 3. Explicit FocusOptions { focus_visible: Some(false) } overrides keyboard modality
        doc.clear_focus();
        assert!(doc.set_focus_to_with_source(btn_id, FocusSource::Keyboard));
        doc.clear_focus();
        assert!(doc.set_focus_to_with_options(
            btn_id,
            FocusSource::Script,
            FocusOptions {
                prevent_scroll: false,
                focus_visible: Some(false),
            },
        ));
        let snap_suppressed = inspect_document(&doc, InspectRequest::default());
        assert_eq!(snap_suppressed.focused_visible, Some(false));
        let btn_suppressed = snap_suppressed
            .nodes
            .iter()
            .find(|n| n.id == btn_id.as_u64())
            .expect("trigger-btn must exist");
        assert_eq!(btn_suppressed.focus_visible, Some(false));
    }

    #[test]
    fn test_inspect_transformed_bounds_and_include_attributes() {
        use blitz_dom::{Attribute, QualName, local_name, ns};
        use blitz_traits::shell::{ColorScheme, Viewport};

        let mut doc = BaseDocument::new(DocumentConfig {
            viewport: Some(Viewport::new(800, 600, 1.0, ColorScheme::Light)),
            ..Default::default()
        });
        let root_id = doc.root_node().id;
        let floating = {
            let mut m = doc.mutate();
            let html =
                m.create_element(QualName::new(None, ns!(html), local_name!("html")), vec![]);
            let body = m.create_element(
                QualName::new(None, ns!(html), local_name!("body")),
                vec![Attribute {
                    name: QualName::new(None, ns!(), local_name!("style")),
                    value: "margin:0;padding:0;".to_string(),
                }],
            );
            let floating = m.create_element(
                QualName::new(None, ns!(html), local_name!("div")),
                vec![
                    Attribute {
                        name: QualName::new(None, ns!(), blitz_dom::LocalName::from("data-slot")),
                        value: "popover-content".to_string(),
                    },
                    Attribute {
                        name: QualName::new(None, ns!(), local_name!("style")),
                        value: "position:absolute;left:0;top:0;width:80px;height:40px;transform:translate3d(200px, 150px, 0);".to_string(),
                    },
                ],
            );
            m.append_children(root_id, &[html]);
            m.append_children(html, &[body]);
            m.append_children(body, &[floating]);
            floating
        };
        doc.resolve_at_time_origin();

        let snap_default = inspect_document(&doc, InspectRequest::default());
        let node_default = snap_default
            .nodes
            .iter()
            .find(|n| n.id == floating.as_u64())
            .expect("floating node must exist");
        let b = node_default.bounds.expect("bounds must be present");
        assert!((b[0] - 200.0).abs() < 1.0, "expected transformed x=200, got {}", b[0]);
        assert!((b[1] - 150.0).abs() < 1.0, "expected transformed y=150, got {}", b[1]);
        assert!(node_default.attributes.is_empty());

        let snap_attrs = inspect_document(
            &doc,
            InspectRequest {
                include_attributes: true,
                ..Default::default()
            },
        );
        let node_attrs = snap_attrs
            .nodes
            .iter()
            .find(|n| n.id == floating.as_u64())
            .expect("floating node must exist");
        assert_eq!(
            node_attrs.attributes.get("data-slot").map(String::as_str),
            Some("popover-content")
        );
    }

    #[test]
    fn test_bridge_resize_rc_with_handler_and_default_fallback() {
        use blitz_host_protocol::{ControlRequest, ControlResponse, ResizeRequest, ResizeResponse};
        use blitz_host_transport::ControlBridgeRequest;
        use std::cell::RefCell;
        use std::rc::Rc;
        use std::sync::mpsc::{channel, sync_channel};

        let doc_rc = Rc::new(RefCell::new(BaseDocument::new(DocumentConfig::default())));
        let (tx, rx) = channel::<ControlBridgeRequest>();
        let mut bridge = HostBridge::new(rx);

        // 1. Default poll_and_service_rc_with returns "Resize handler not configured" without redraw
        let (unconf_tx, unconf_rx) = sync_channel(1);
        tx.send(ControlBridgeRequest {
            request: ControlRequest::Resize(ResizeRequest {
                window_id: None,
                width: 390,
                height: 844,
            }),
            reply: unconf_tx,
        })
        .unwrap();

        let res_unconf = bridge.poll_and_service_rc_with(&doc_rc, 1, |_, _| Err("no actions".into()));
        assert_eq!(res_unconf.responded, 1);
        assert!(!res_unconf.needs_redraw);
        match unconf_rx.recv().unwrap() {
            ControlResponse::ResizeSuccess(r) => {
                assert!(!r.success);
                assert_eq!(r.message.as_deref(), Some("Resize handler not configured"));
            }
            other => panic!("expected ResizeSuccess, got {other:?}"),
        }

        // 2. Configured resize handler succeeding sets needs_redraw = true and updates viewport
        let (ok_tx, ok_rx) = sync_channel(1);
        tx.send(ControlBridgeRequest {
            request: ControlRequest::Resize(ResizeRequest {
                window_id: Some(1),
                width: 390,
                height: 844,
            }),
            reply: ok_tx,
        })
        .unwrap();

        let res_ok = bridge.poll_and_service_rc_with_resize(
            &doc_rc,
            2,
            |_, _| Err("no actions".into()),
            |req, doc_rc| {
                let phys_w = req.width * 2;
                let phys_h = req.height * 2;
                doc_rc.borrow_mut().viewport_mut().window_size = (phys_w, phys_h);
                ResizeResponse {
                    success: true,
                    logical_width: req.width,
                    logical_height: req.height,
                    physical_width: phys_w,
                    physical_height: phys_h,
                    scale_factor: 2.0,
                    message: None,
                }
            },
        );
        assert_eq!(res_ok.responded, 1);
        assert!(res_ok.needs_redraw);
        assert_eq!(doc_rc.borrow().viewport().window_size, (780, 1688));
        match ok_rx.recv().unwrap() {
            ControlResponse::ResizeSuccess(r) => {
                assert!(r.success);
                assert_eq!(r.logical_width, 390);
                assert_eq!(r.logical_height, 844);
                assert_eq!(r.physical_width, 780);
                assert_eq!(r.physical_height, 1688);
                assert_eq!(r.scale_factor, 2.0);
            }
            other => panic!("expected ResizeSuccess, got {other:?}"),
        }

        // 3. Configured resize handler returning success=false does not set needs_redraw
        let (zero_tx, zero_rx) = sync_channel(1);
        tx.send(ControlBridgeRequest {
            request: ControlRequest::Resize(ResizeRequest {
                window_id: None,
                width: 0,
                height: 844,
            }),
            reply: zero_tx,
        })
        .unwrap();

        let res_zero = bridge.poll_and_service_rc_with_resize(
            &doc_rc,
            3,
            |_, _| Err("no actions".into()),
            |req, _| ResizeResponse {
                success: false,
                logical_width: req.width,
                logical_height: req.height,
                physical_width: 0,
                physical_height: 0,
                scale_factor: 2.0,
                message: Some("Invalid dimensions".into()),
            },
        );
        assert_eq!(res_zero.responded, 1);
        assert!(!res_zero.needs_redraw);
        match zero_rx.recv().unwrap() {
            ControlResponse::ResizeSuccess(r) => assert!(!r.success),
            other => panic!("expected ResizeSuccess, got {other:?}"),
        }
    }
}
