use std::collections::{BTreeMap, HashSet};

use blitz_dom::{BaseDocument, NodeData, NodeId};
use blitz_host_protocol::{ElementTarget, QueryMatch, QueryRequest, QueryResponse};

/// Resolves an element target against the live `BaseDocument`.
///
/// Supports either:
/// 1. Direct numeric node ID: verifies that the node exists in the document.
/// 2. CSS selector string: queries the live document using `doc.query_selector` backed by Stylo.
///    If an unadorned ID string was passed (e.g. without `#`), falls back to `doc.get_element_by_id`.
///
/// Returns:
/// - `Ok(Some(u64))` on successful resolution.
/// - `Ok(None)` if no target was specified.
/// - `Err(String)` if a target was specified but not found or the selector was invalid.
pub fn resolve_target_in_doc(
    doc: &BaseDocument,
    target: Option<&ElementTarget>,
    node_id: Option<u64>,
    selector: Option<&str>,
) -> Result<Option<u64>, String> {
    // 1. Resolve explicit ElementTarget if provided
    if let Some(target) = target {
        return match target {
            ElementTarget::Id(id) => {
                let nid = NodeId::from_u64(*id);
                if doc.get_node(nid).is_some() {
                    Ok(Some(*id))
                } else {
                    Err(format!("Node #{id} not found in document"))
                }
            }
            ElementTarget::Selector(sel) => resolve_selector_in_doc(doc, sel),
        };
    }

    // 2. Fall back to selector field if provided
    if let Some(sel) = selector {
        return resolve_selector_in_doc(doc, sel);
    }

    // 3. Fall back to direct numeric node_id field if provided
    if let Some(id) = node_id {
        let nid = NodeId::from_u64(id);
        if doc.get_node(nid).is_some() {
            Ok(Some(id))
        } else {
            Err(format!("Node #{id} not found in document"))
        }
    } else {
        Ok(None)
    }
}

fn resolve_selector_in_doc(doc: &BaseDocument, raw_sel: &str) -> Result<Option<u64>, String> {
    let trimmed = raw_sel.trim();
    if trimmed.is_empty() {
        return Err("Empty selector provided".to_string());
    }

    // 1. Execute live CSS selector query via Blitz Stylo engine
    match doc.query_selector(trimmed) {
        Ok(Some(matched_node)) => Ok(Some(matched_node.as_u64())),
        Ok(None) => {
            // Check fallback for bare ID without leading '#'
            let fallback_id = trimmed.strip_prefix('#').unwrap_or(trimmed);
            if let Some(matched_node) = doc.get_element_by_id(fallback_id) {
                return Ok(Some(matched_node.as_u64()));
            }
            Err(format!(
                "Element matching selector '{trimmed}' not found in document"
            ))
        }
        Err(err) => {
            // If selector parsing failed (e.g. invalid CSS syntax), try bare element id fallback
            let fallback_id = trimmed.strip_prefix('#').unwrap_or(trimmed);
            if let Some(matched_node) = doc.get_element_by_id(fallback_id) {
                return Ok(Some(matched_node.as_u64()));
            }
            Err(format!("Invalid CSS selector '{trimmed}': {err:?}"))
        }
    }
}

fn collect_descendant_text(doc: &BaseDocument, node_id: NodeId, out: &mut String) {
    let Some(node) = doc.get_node(node_id) else {
        return;
    };
    match &node.data {
        NodeData::Text(t) => {
            if !out.is_empty() && !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
            out.push_str(&t.content);
        }
        NodeData::Element(_) | NodeData::AnonymousBlock(_) | NodeData::Document(_) => {
            for &child in &node.children {
                collect_descendant_text(doc, child, out);
            }
        }
        NodeData::Comment { .. } => {}
    }
}

fn normalize_text(raw: &str) -> Option<String> {
    let mut normalized = String::new();
    for word in raw.split_whitespace() {
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        normalized.push_str(word);
    }
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Query all matching elements in `doc` using `query_selector_all` (or `query_selector_all_in`
/// when `request.scope` is set), returning matches in document order with transform-aware bounds,
/// recursive descendant text, requested attributes, and visibility status.
pub fn query_nodes_in_doc(doc: &BaseDocument, request: &QueryRequest) -> QueryResponse {
    let trimmed = request.selector.trim();
    if trimmed.is_empty() {
        return QueryResponse {
            matches: Vec::new(),
            message: Some("Empty selector provided".to_string()),
        };
    }

    let matched_ids = if let Some(scope) = &request.scope {
        let scope_id = match resolve_target_in_doc(doc, Some(scope), None, None) {
            Ok(Some(id)) => NodeId::from_u64(id),
            Ok(None) => doc.root_node().id,
            Err(err) => {
                return QueryResponse {
                    matches: Vec::new(),
                    message: Some(err),
                };
            }
        };
        match doc.query_selector_all_in(scope_id, trimmed) {
            Ok(ids) => ids,
            Err(err) => {
                return QueryResponse {
                    matches: Vec::new(),
                    message: Some(format!("Invalid CSS selector '{trimmed}': {err:?}")),
                };
            }
        }
    } else {
        match doc.query_selector_all(trimmed) {
            Ok(ids) => ids,
            Err(err) => {
                return QueryResponse {
                    matches: Vec::new(),
                    message: Some(format!("Invalid CSS selector '{trimmed}': {err:?}")),
                };
            }
        }
    };

    let excluded_containers: HashSet<NodeId> = if let Some(excl) = request
        .exclude_within
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match doc.query_selector_all(excl) {
            Ok(ids) => ids.into_iter().collect(),
            Err(err) => {
                return QueryResponse {
                    matches: Vec::new(),
                    message: Some(format!(
                        "Invalid exclude_within CSS selector '{excl}': {err:?}"
                    )),
                };
            }
        }
    } else {
        HashSet::new()
    };

    let mut matches = Vec::with_capacity(matched_ids.len());
    for node_id in matched_ids {
        if !excluded_containers.is_empty() {
            let mut has_excluded_ancestor = false;
            let mut curr = doc.get_node(node_id).and_then(|n| n.parent);
            while let Some(anc) = curr {
                if excluded_containers.contains(&anc) {
                    has_excluded_ancestor = true;
                    break;
                }
                curr = doc.get_node(anc).and_then(|n| n.parent);
            }
            if has_excluded_ancestor {
                continue;
            }
        }

        let Some(node) = doc.get_node(node_id) else {
            continue;
        };
        let Some(elem) = node.element_data() else {
            continue;
        };

        let tag = elem.name.local.to_string();

        let mut raw_text = String::new();
        collect_descendant_text(doc, node_id, &mut raw_text);
        let text = normalize_text(&raw_text).or_else(|| {
            let fallback = elem
                .text_input_data()
                .map(|input| input.editor.raw_text().to_string())
                .or_else(|| {
                    elem.attrs
                        .iter()
                        .find(|a| &*a.name.local == "value")
                        .map(|a| a.value.to_string())
                })?;
            normalize_text(&fallback)
        });

        let bounds = if let Some(rect) = doc.transformed_border_box_in_page(node_id) {
            Some([
                rect.x as f32,
                rect.y as f32,
                rect.width as f32,
                rect.height as f32,
            ])
        } else {
            let layout = node.final_layout();
            let pos = node.absolute_position(0.0, 0.0);
            Some([pos.x, pos.y, layout.size.width, layout.size.height])
        };

        let viewport_bounds = doc.bounding_client_rect(node_id).map(|rect| {
            [
                rect.x as f32,
                rect.y as f32,
                rect.width as f32,
                rect.height as f32,
            ]
        });

        let mut attributes = BTreeMap::new();
        if request.attributes.is_empty() {
            for attr in elem.attrs.iter() {
                attributes.insert(attr.name.local.to_string(), attr.value.to_string());
            }
        } else {
            for attr in elem.attrs.iter() {
                let name: &str = &attr.name.local;
                if request.attributes.iter().any(|wanted| wanted == name) {
                    attributes.insert(name.to_string(), attr.value.to_string());
                }
            }
        }

        let has_non_zero_bounds = bounds.is_some_and(|b| b[2] > 0.0 && b[3] > 0.0);
        let has_hidden_attr = elem.attrs.iter().any(|a| &*a.name.local == "hidden");
        let is_displayed = node.primary_styles().is_some()
            && doc.resolved_style_value(node_id, "display") != "none";
        let is_visible_style = !matches!(
            doc.resolved_style_value(node_id, "visibility").as_str(),
            "hidden" | "collapse"
        );
        let visible = has_non_zero_bounds && !has_hidden_attr && is_displayed && is_visible_style;

        matches.push(QueryMatch {
            node_id: node_id.as_u64(),
            tag,
            text,
            bounds,
            viewport_bounds,
            attributes,
            visible,
        });
    }

    QueryResponse {
        matches,
        message: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_dom::DocumentConfig;

    #[test]
    fn test_resolve_target_by_node_id() {
        let doc = BaseDocument::new(DocumentConfig::default());
        let root_id = doc.root_node().id.as_u64();

        // Valid node ID
        let res = resolve_target_in_doc(&doc, Some(&ElementTarget::Id(root_id)), None, None);
        assert_eq!(res, Ok(Some(root_id)));

        // Non-existent node ID
        let res = resolve_target_in_doc(&doc, Some(&ElementTarget::Id(9999999)), None, None);
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("not found in document"));
    }

    #[test]
    fn test_resolve_target_none() {
        let doc = BaseDocument::new(DocumentConfig::default());
        let res = resolve_target_in_doc(&doc, None, None, None);
        assert_eq!(res, Ok(None));
    }

    #[test]
    fn test_query_nodes_in_doc_multi_match_text_attrs_visibility_scope_and_exclude() {
        use blitz_dom::{Attribute, QualName, local_name, ns};
        use blitz_traits::shell::{ColorScheme, Viewport};

        let mut doc = BaseDocument::new(DocumentConfig {
            viewport: Some(Viewport::new(800, 600, 1.0, ColorScheme::Light)),
            ..Default::default()
        });
        let root_id = doc.root_node().id;

        let attr = |k: &str, v: &str| Attribute {
            name: QualName::new(None, ns!(), blitz_dom::LocalName::from(k)),
            value: v.to_string(),
        };

        let (h2_top, preview_box, inner_h2, hidden_none, zero_box, scoped_target) = {
            let mut m = doc.mutate();
            let html =
                m.create_element(QualName::new(None, ns!(html), local_name!("html")), vec![]);
            let body =
                m.create_element(QualName::new(None, ns!(html), local_name!("body")), vec![]);
            let main = m.create_element(
                QualName::new(None, ns!(html), local_name!("main")),
                vec![attr("id", "main-scope")],
            );

            let h2_top = m.create_element(
                QualName::new(None, ns!(html), local_name!("h2")),
                vec![attr("style", "display:block;width:200px;height:30px;")],
            );
            let t1 = m.create_text_node("  Hero ");
            let span = m.create_element(
                QualName::new(None, ns!(html), local_name!("span")),
                vec![],
            );
            let t2 = m.create_text_node("  Section  ");
            m.append_children(span, &[t2]);
            m.append_children(h2_top, &[t1, span]);

            let preview_box = m.create_element(
                QualName::new(None, ns!(html), local_name!("div")),
                vec![
                    attr("data-slot", "component-preview"),
                    attr("data-lens-component", "card-hero"),
                    attr("style", "display:block;width:300px;height:120px;"),
                ],
            );
            let inner_h2 = m.create_element(
                QualName::new(None, ns!(html), local_name!("h2")),
                vec![attr("style", "display:block;width:150px;height:24px;")],
            );
            let t3 = m.create_text_node("Demo Internal Heading");
            m.append_children(inner_h2, &[t3]);
            m.append_children(preview_box, &[inner_h2]);

            let hidden_none = m.create_element(
                QualName::new(None, ns!(html), local_name!("div")),
                vec![
                    attr("data-kind", "vis-test"),
                    attr("style", "display:none;width:100px;height:40px;"),
                ],
            );
            let zero_box = m.create_element(
                QualName::new(None, ns!(html), local_name!("div")),
                vec![
                    attr("data-kind", "vis-test"),
                    attr("style", "display:block;width:0;height:0;"),
                ],
            );
            let scoped_target = m.create_element(
                QualName::new(None, ns!(html), local_name!("button")),
                vec![
                    attr("data-kind", "vis-test"),
                    attr("style", "display:block;width:80px;height:32px;"),
                ],
            );
            let t4 = m.create_text_node("Click Me");
            m.append_children(scoped_target, &[t4]);

            m.append_children(root_id, &[html]);
            m.append_children(html, &[body]);
            m.append_children(
                body,
                &[h2_top, preview_box, main],
            );
            m.append_children(main, &[hidden_none, zero_box, scoped_target]);

            (
                h2_top,
                preview_box,
                inner_h2,
                hidden_none,
                zero_box,
                scoped_target,
            )
        };
        doc.resolve_at_time_origin();

        // 1. Combined selector with exclude_within keeps preview_box self while excluding inner_h2
        let resp = query_nodes_in_doc(
            &doc,
            &QueryRequest {
                window_id: None,
                selector: "h2, [data-slot='component-preview']".to_string(),
                scope: None,
                attributes: vec!["data-slot".to_string(), "data-lens-component".to_string()],
                exclude_within: Some("[data-slot='component-preview']".to_string()),
            },
        );
        assert!(resp.message.is_none());
        let ids: Vec<u64> = resp.matches.iter().map(|m| m.node_id).collect();
        assert_eq!(ids, vec![h2_top.as_u64(), preview_box.as_u64()]);
        assert!(!ids.contains(&inner_h2.as_u64()));

        // Verify recursive normalized descendant text on h2_top
        assert_eq!(resp.matches[0].tag, "h2");
        assert_eq!(resp.matches[0].text.as_deref(), Some("Hero Section"));
        assert!(resp.matches[0].visible);

        // Verify filtered attributes on preview_box (style excluded because attributes filter is non-empty)
        assert_eq!(
            resp.matches[1].attributes.get("data-slot").map(String::as_str),
            Some("component-preview")
        );
        assert_eq!(
            resp.matches[1]
                .attributes
                .get("data-lens-component")
                .map(String::as_str),
            Some("card-hero")
        );
        assert!(!resp.matches[1].attributes.contains_key("style"));

        // 2. Scoped query + visibility flags (display:none, 0x0, visible button)
        let scoped = query_nodes_in_doc(
            &doc,
            &QueryRequest {
                window_id: None,
                selector: "[data-kind='vis-test']".to_string(),
                scope: Some(ElementTarget::Selector("#main-scope".to_string())),
                attributes: vec![],
                exclude_within: None,
            },
        );
        assert_eq!(scoped.matches.len(), 3);
        assert_eq!(scoped.matches[0].node_id, hidden_none.as_u64());
        assert!(!scoped.matches[0].visible);
        assert_eq!(scoped.matches[1].node_id, zero_box.as_u64());
        assert!(!scoped.matches[1].visible);
        assert_eq!(scoped.matches[2].node_id, scoped_target.as_u64());
        assert!(scoped.matches[2].visible);
        assert_eq!(scoped.matches[2].text.as_deref(), Some("Click Me"));
        assert!(scoped.matches[2].attributes.contains_key("style"));
    }
}
