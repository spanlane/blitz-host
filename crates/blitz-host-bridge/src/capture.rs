use anyrender::{AntiAliasing, PaintScene};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{BaseDocument, NodeId};
use blitz_host_protocol::{CaptureRequest, CaptureResponse};
use peniko::Fill;
use peniko::kurbo::Rect;

/// Capture a visual screenshot of `doc` as PNG bytes at the current viewport size.
///
/// Returns `(width, height, png_bytes)` on success.
pub fn capture_document_png(doc: &mut BaseDocument) -> Result<(u32, u32, Vec<u8>), String> {
    capture_document_node_png(doc, None).map(|(w, h, _, bytes)| (w, h, bytes))
}

/// Capture visual screenshot of `doc`, optionally cropped to a target `node_id`'s layout bounds.
///
/// Returns `(width, height, Option<target_node_id>, png_bytes)` on success.
pub fn capture_document_node_png(
    doc: &mut BaseDocument,
    target_node_id: Option<u64>,
) -> Result<(u32, u32, Option<u64>, Vec<u8>), String> {
    let (mut width, mut height) = doc.viewport().window_size;
    if width == 0 {
        width = 800;
    }
    if height == 0 {
        height = 600;
    }
    let scale = doc.viewport().scale_f64();

    // 1. If target_node_id is specified, resolve node bounds before rendering
    let crop_rect = if let Some(target_id) = target_node_id {
        let nid = NodeId::from_u64(target_id);
        let node = doc
            .get_node(nid)
            .ok_or_else(|| format!("Target node #{target_id} not found in document"))?;

        let vp_scroll = doc.viewport_scroll();
        let (vis_x, vis_y, css_w, css_h) = if let Some(rect) = doc.bounding_client_rect(nid) {
            (rect.x, rect.y, rect.width, rect.height)
        } else {
            let pos = node.absolute_position(0.0, 0.0);
            let size = node.final_layout().size;
            (
                pos.x as f64 - vp_scroll.x,
                pos.y as f64 - vp_scroll.y,
                size.width as f64,
                size.height as f64,
            )
        };

        if css_w <= 0.0 || css_h <= 0.0 {
            return Err(format!(
                "Target node #{target_id} has zero or invalid layout dimensions ({css_w}x{css_h})"
            ));
        }

        // Convert CSS points/pixels to physical buffer pixels
        let crop_x = (vis_x * scale).round() as i32;
        let crop_y = (vis_y * scale).round() as i32;
        let crop_w = (css_w * scale).round() as i32;
        let crop_h = (css_h * scale).round() as i32;

        let left = crop_x.max(0).min(width as i32) as u32;
        let top = crop_y.max(0).min(height as i32) as u32;
        let right = (crop_x + crop_w).max(0).min(width as i32) as u32;
        let bottom = (crop_y + crop_h).max(0).min(height as i32) as u32;

        let final_w = right.saturating_sub(left);
        let final_h = bottom.saturating_sub(top);

        if final_w == 0 || final_h == 0 {
            return Err(format!(
                "Target node #{target_id} has no visible pixels in viewport (bounds: [{}, {}, {}, {}], viewport: {}x{}, viewport_scroll: [{}, {}])",
                vis_x, vis_y, css_w, css_h, width, height, vp_scroll.x, vp_scroll.y
            ));
        }

        Some((left, top, final_w, final_h))
    } else {
        None
    };

    // 2. Render document scene into an RGBA buffer via Vello CPU image renderer
    let full_buffer = anyrender::render_to_buffer::<VelloCpuImageRenderer, _>(
        |scene| {
            // Fill background with white by default
            scene.fill(
                Fill::NonZero,
                Default::default(),
                blitz_dom::util::Color::WHITE,
                Default::default(),
                &Rect::new(0.0, 0.0, width as f64, height as f64),
                AntiAliasing::default(),
            );

            // Paint the live Blitz document scene (visual_zoom = 1.0; HiDPI scale is already in doc.viewport())
            blitz_paint::paint_scene(scene, doc, 1.0, width, height, 0, 0);
        },
        width,
        height,
    );

    // 3. Extract sub-region if cropped, or use full buffer
    let (final_width, final_height, image_buffer) =
        if let Some((left, top, crop_w, crop_h)) = crop_rect {
            let mut cropped = Vec::with_capacity((crop_w * crop_h * 4) as usize);
            let bottom = top + crop_h;
            for y in top..bottom {
                let row_start = ((y * width + left) * 4) as usize;
                let row_end = row_start + (crop_w * 4) as usize;
                cropped.extend_from_slice(&full_buffer[row_start..row_end]);
            }
            (crop_w, crop_h, cropped)
        } else {
            (width, height, full_buffer)
        };

    // 4. Encode RGBA buffer into PNG bytes
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, final_width, final_height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("Failed to initialize PNG header: {e}"))?;
        writer
            .write_image_data(&image_buffer)
            .map_err(|e| format!("Failed to encode PNG image data: {e}"))?;
    }

    Ok((final_width, final_height, target_node_id, png_bytes))
}

/// Capture visual screenshot of `doc` and write directly to `request.output_path`.
pub fn capture_document(doc: &mut BaseDocument, request: CaptureRequest) -> CaptureResponse {
    let target = request.target();
    let node_id = request.node_id;
    let selector = request.selector;
    let output_path = request.output_path;

    let target_node_id = match crate::target::resolve_target_in_doc(
        doc,
        target.as_ref(),
        node_id,
        selector.as_deref(),
    ) {
        Ok(resolved) => resolved,
        Err(err) => {
            return CaptureResponse {
                success: false,
                file_path: output_path,
                width: 0,
                height: 0,
                format: "png".to_string(),
                node_id: None,
                bytes: 0,
                message: Some(err),
            };
        }
    };

    match capture_document_node_png(doc, target_node_id) {
        Ok((width, height, node_id, png_bytes)) => {
            let target_file = std::path::Path::new(&output_path);
            if let Some(parent) = target_file.parent()
                && !parent.as_os_str().is_empty()
                && let Err(e) = std::fs::create_dir_all(parent)
            {
                return CaptureResponse {
                    success: false,
                    file_path: output_path,
                    width: 0,
                    height: 0,
                    format: "png".to_string(),
                    node_id: target_node_id,
                    bytes: 0,
                    message: Some(format!("Failed to create parent directory: {e}")),
                };
            }

            if let Err(e) = std::fs::write(target_file, &png_bytes) {
                return CaptureResponse {
                    success: false,
                    file_path: output_path,
                    width: 0,
                    height: 0,
                    format: "png".to_string(),
                    node_id: target_node_id,
                    bytes: 0,
                    message: Some(format!("Failed to write capture to file: {e}")),
                };
            }

            let message = if let Some(nid) = node_id {
                format!(
                    "Captured node #{nid} cropped to {width}x{height} PNG visual screenshot to {output_path} ({} bytes)",
                    png_bytes.len()
                )
            } else {
                format!(
                    "Captured {width}x{height} PNG visual screenshot to {output_path} ({} bytes)",
                    png_bytes.len()
                )
            };

            CaptureResponse {
                success: true,
                file_path: output_path,
                width,
                height,
                format: "png".to_string(),
                node_id,
                bytes: png_bytes.len(),
                message: Some(message),
            }
        }
        Err(err) => CaptureResponse {
            success: false,
            file_path: output_path,
            width: 0,
            height: 0,
            format: "png".to_string(),
            node_id: target_node_id,
            bytes: 0,
            message: Some(err),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_dom::{
        Attribute, DocumentConfig, QualName, ScrollBehavior, ScrollLogicalPosition, local_name, ns,
    };
    use blitz_traits::shell::{ColorScheme, Viewport};

    fn div(mutator: &mut blitz_dom::DocumentMutator<'_>, style: &str) -> NodeId {
        mutator.create_element(
            QualName::new(None, ns!(html), local_name!("div")),
            vec![Attribute {
                name: QualName::new(None, ns!(), local_name!("style")),
                value: style.to_string(),
            }],
        )
    }

    #[test]
    fn capture_node_below_viewport_requires_scroll_into_view() {
        let mut doc = BaseDocument::new(DocumentConfig {
            viewport: Some(Viewport::new(800, 600, 1.0, ColorScheme::Light)),
            ..Default::default()
        });
        let root_id = doc.root_node().id;
        let target = {
            let mut m = doc.mutate();
            let spacer = div(&mut m, "display:block;width:100px;height:1000px;");
            let target = div(
                &mut m,
                "display:block;width:120px;height:80px;background:#ff0000;",
            );
            let html =
                m.create_element(QualName::new(None, ns!(html), local_name!("html")), vec![]);
            let body =
                m.create_element(QualName::new(None, ns!(html), local_name!("body")), vec![]);
            m.append_children(root_id, &[html]);
            m.append_children(html, &[body]);
            m.append_children(body, &[spacer, target]);
            target
        };
        doc.resolve_at_time_origin();

        let bounds = doc.get_node(target).unwrap().absolute_position(0.0, 0.0);
        assert!(
            bounds.y >= 600.0,
            "bounds {bounds:?}: target must start below the viewport"
        );

        let err = capture_document_node_png(&mut doc, Some(target.as_u64())).unwrap_err();
        assert!(err.contains("no visible pixels"), "unexpected error: {err}");
        assert!(err.contains("viewport_scroll"), "unexpected error: {err}");

        doc.scroll_into_view(
            target,
            ScrollBehavior::Instant,
            ScrollLogicalPosition::Nearest,
            ScrollLogicalPosition::Nearest,
        );
        assert!(doc.viewport_scroll().y > 0.0, "viewport must have scrolled");

        let (w, h, id, png) = capture_document_node_png(&mut doc, Some(target.as_u64()))
            .expect("capture must succeed after scroll");
        assert_eq!(id, Some(target.as_u64()));
        assert_eq!((w, h), (120, 80));
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    }

    #[test]
    fn capture_node_at_retina_scale_avoids_double_scaling() {
        let mut doc = BaseDocument::new(DocumentConfig {
            viewport: Some(Viewport::new(400, 200, 2.0, ColorScheme::Light)),
            ..Default::default()
        });
        let root_id = doc.root_node().id;
        let target = {
            let mut m = doc.mutate();
            let target = div(
                &mut m,
                "position:absolute;left:120px;top:40px;width:60px;height:40px;background:#ff0000;",
            );
            let html =
                m.create_element(QualName::new(None, ns!(html), local_name!("html")), vec![]);
            let body = m.create_element(
                QualName::new(None, ns!(html), local_name!("body")),
                vec![Attribute {
                    name: QualName::new(None, ns!(), local_name!("style")),
                    value: "margin:0;padding:0;".to_string(),
                }],
            );
            m.append_children(root_id, &[html]);
            m.append_children(html, &[body]);
            m.append_children(body, &[target]);
            target
        };
        doc.resolve_at_time_origin();

        let (w, h, id, png_bytes) = capture_document_node_png(&mut doc, Some(target.as_u64()))
            .expect("Retina capture must succeed");
        assert_eq!(id, Some(target.as_u64()));
        assert_eq!((w, h), (120, 80));

        let decoder = png::Decoder::new(png_bytes.as_slice());
        let mut reader = decoder.read_info().expect("valid PNG header");
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).expect("decode PNG frame");
        assert_eq!((info.width, info.height), (120, 80));

        let cx = (info.width / 2) as usize;
        let cy = (info.height / 2) as usize;
        let idx = (cy * info.width as usize + cx) * 4;
        let pixel = (buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]);
        assert_eq!(
            pixel,
            (255, 0, 0, 255),
            "center pixel must be red (not double-scaled off-crop)"
        );
    }

    #[test]
    fn capture_transformed_modal_and_translate3d_crops_visual_rect() {
        let mut doc = BaseDocument::new(DocumentConfig {
            viewport: Some(Viewport::new(800, 600, 1.0, ColorScheme::Light)),
            ..Default::default()
        });
        let root_id = doc.root_node().id;
        let (modal, floating) = {
            let mut m = doc.mutate();
            let modal = div(
                &mut m,
                "position:fixed;top:50%;left:50%;width:100px;height:60px;transform:translate(-50%, -50%);background:#00ff00;",
            );
            let floating = div(
                &mut m,
                "position:absolute;left:0;top:0;width:80px;height:40px;transform:translate3d(200px, 150px, 0);background:#0000ff;",
            );
            let html =
                m.create_element(QualName::new(None, ns!(html), local_name!("html")), vec![]);
            let body = m.create_element(
                QualName::new(None, ns!(html), local_name!("body")),
                vec![Attribute {
                    name: QualName::new(None, ns!(), local_name!("style")),
                    value: "margin:0;padding:0;".to_string(),
                }],
            );
            m.append_children(root_id, &[html]);
            m.append_children(html, &[body]);
            m.append_children(body, &[modal, floating]);
            (modal, floating)
        };
        doc.resolve_at_time_origin();

        let modal_rect = doc
            .bounding_client_rect(modal)
            .expect("modal bounding_client_rect");
        assert!((modal_rect.x - 350.0).abs() < 1.0, "modal x={}", modal_rect.x);
        assert!((modal_rect.y - 270.0).abs() < 1.0, "modal y={}", modal_rect.y);

        let (mw, mh, _, modal_png) = capture_document_node_png(&mut doc, Some(modal.as_u64()))
            .expect("modal capture must succeed");
        assert_eq!((mw, mh), (100, 60));
        let mut reader = png::Decoder::new(modal_png.as_slice())
            .read_info()
            .expect("valid PNG");
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).expect("decode PNG");
        let idx = ((info.height / 2) * info.width + (info.width / 2)) as usize * 4;
        assert_eq!(
            (buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]),
            (0, 255, 0, 255),
            "modal center pixel must be green (cropped at transformed visual rect)"
        );

        let float_rect = doc
            .bounding_client_rect(floating)
            .expect("floating bounding_client_rect");
        assert!(
            (float_rect.x - 200.0).abs() < 1.0,
            "floating x={}",
            float_rect.x
        );
        assert!(
            (float_rect.y - 150.0).abs() < 1.0,
            "floating y={}",
            float_rect.y
        );

        let (fw, fh, _, float_png) = capture_document_node_png(&mut doc, Some(floating.as_u64()))
            .expect("floating capture must succeed");
        assert_eq!((fw, fh), (80, 40));
        let mut reader = png::Decoder::new(float_png.as_slice())
            .read_info()
            .expect("valid PNG");
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).expect("decode PNG");
        let idx = ((info.height / 2) * info.width + (info.width / 2)) as usize * 4;
        assert_eq!(
            (buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]),
            (0, 0, 255, 255),
            "floating center pixel must be blue (cropped at translate3d visual rect)"
        );
    }
}
