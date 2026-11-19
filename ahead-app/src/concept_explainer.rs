use std::collections::HashMap;
use std::io::Write;
use std::sync::Arc;

use gpui_base::text::{MarkdownNode, MarkdownParseContext, markdown_ast::Node};
use gpui_kit::component::attachment::{
    Attachment, AttachmentActions, AttachmentContent, AttachmentTitle,
};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Sizable, WindowExt};
use gpui_kit::{
    AnyElement, App, Global, InteractiveElement, IntoElement, ParentElement,
    SharedString, div,
};
use gpui_kit_assets::IconName;
use serde::Deserialize;

pub(crate) const BLOCK: &str = "ahead-explainer";

pub(crate) fn spoken_answer(content: &str) -> &str {
    let Some((answer, payload)) = content.rsplit_once("\n```ahead-explainer\n")
    else {
        return content;
    };
    if payload
        .trim_end()
        .strip_suffix("\n```")
        .and_then(ConceptExplainer::parse)
        .is_some()
    {
        answer.trim_end()
    } else {
        content
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq, Hash)]
#[serde(deny_unknown_fields)]
struct ConceptExplainer {
    title: String,
    steps: Vec<Step>,
}

#[derive(Debug, Deserialize, PartialEq, Eq, Hash)]
#[serde(deny_unknown_fields)]
struct Step {
    title: String,
    detail: String,
}

impl ConceptExplainer {
    fn parse(value: &str) -> Option<Self> {
        if value.len() > 12 * 1024 {
            return None;
        }
        let explainer: Self = serde_json::from_str(value).ok()?;
        let is_valid = |value: &str, max_len| {
            value.len() <= max_len && !value.trim().is_empty()
        };
        if !is_valid(&explainer.title, 120)
            || !(2..=7).contains(&explainer.steps.len())
            || !explainer.steps.iter().all(|step| {
                is_valid(&step.title, 120) && is_valid(&step.detail, 800)
            })
        {
            return None;
        }
        Some(explainer)
    }

    fn write_page(&self, mut output: impl Write) -> std::io::Result<()> {
        let title = escape_html(&self.title);
        writeln!(
            output,
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>{title}</title>
<style>{}</style>
</head>
<body>
<main>
<h1>{title}</h1>
<ol class="flow" role="list">"#,
            include_str!("concept_explainer.css"),
        )?;
        for (index, step) in self.steps.iter().enumerate() {
            writeln!(
                output,
                r#"<li><details name="walkthrough"{}><summary>{}</summary><p>{}</p></details></li>"#,
                if index == 0 { " open" } else { "" },
                escape_html(&step.title),
                escape_html(&step.detail),
            )?;
        }
        writeln!(output, "</ol></main></body></html>")
    }
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(crate) fn parse_block(
    node: &Node,
    cx: &MarkdownParseContext<'_>,
) -> Option<MarkdownNode> {
    let Node::Code(code) = node else {
        return None;
    };
    if code.lang.as_deref() != Some(BLOCK) || code.meta.is_some() {
        return None;
    }
    // Markdown accepts an unclosed fence while the response is still streaming.
    let explainer = cx
        .node_source(node)
        .and_then(|source| source.lines().last())
        .filter(|line| line.trim() == "```")
        .and_then(|_| ConceptExplainer::parse(&code.value));
    let title = explainer.as_ref().map(|explainer| explainer.title.clone());
    let mut block = MarkdownNode::new(BLOCK, explainer.map(Arc::new));
    if let Some(title) = title {
        block = block.text(title).markdown(code.value.clone());
    }
    Some(block)
}

pub(crate) fn render_block(
    node: &MarkdownNode,
    message_id: &str,
    is_streaming: bool,
) -> AnyElement {
    if is_streaming {
        return div().into_any_element();
    }
    let Some(Some(explainer)) = node.data::<Option<Arc<ConceptExplainer>>>() else {
        return div()
            .child("Visual walkthrough unavailable.")
            .into_any_element();
    };
    let title = AttachmentTitle::new(explainer.title.clone());
    let explainer = Arc::clone(explainer);
    let offset = node.source_range().map_or(0, |range| range.start);
    let button_id = format!("open-explainer-{message_id}-{offset}");
    let selector = button_id.clone();
    let open = Button::new(SharedString::from(button_id))
        .small()
        .ghost()
        .label("Open in browser")
        .icon(IconName::ArrowUpRight)
        .tooltip("Open the visual walkthrough in your browser")
        .on_click(move |_, window, cx| {
            if let Err(error) = open_explainer(&explainer, cx) {
                let message =
                    format!("Could not open the visual walkthrough. {error}");
                window.push_notification(Notification::error(message), cx);
            }
        });
    Attachment::new()
        .content(AttachmentContent::new().title(title))
        .actions(
            AttachmentActions::new()
                .child(div().debug_selector(|| selector).child(open)),
        )
        .into_any_element()
}

#[derive(Default)]
struct PreviewFiles(HashMap<Arc<ConceptExplainer>, tempfile::TempPath>);

impl Global for PreviewFiles {}

fn open_explainer(
    explainer: &Arc<ConceptExplainer>,
    cx: &mut App,
) -> anyhow::Result<()> {
    use std::collections::hash_map::Entry;

    let previews = cx.default_global::<PreviewFiles>();
    let preview = match previews.0.entry(Arc::clone(explainer)) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => {
            let mut file = tempfile::Builder::new()
                .prefix("ahead-walkthrough-")
                .suffix(".html")
                .tempfile()?;
            explainer.write_page(&mut file)?;
            file.flush()?;
            entry.insert(file.into_temp_path())
        }
    };
    let url = lsp_types::Url::from_file_path(&*preview)
        .map_err(|()| anyhow::anyhow!("The preview path is invalid."))?;
    cx.open_url(url.as_str());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explainer_rejects_incomplete_and_oversized_content() {
        assert!(
            ConceptExplainer::parse(r#"{"title":"A lesson","steps":[]}"#).is_none()
        );
        assert!(ConceptExplainer::parse(&" ".repeat(12 * 1024 + 1)).is_none());
        let one_step =
            r#"{"title":"A lesson","steps":[{"title":"Start","detail":"See it"}]}"#;
        assert!(ConceptExplainer::parse(one_step).is_none());
    }

    #[test]
    fn explainer_writes_only_escaped_text_to_the_page() -> anyhow::Result<()> {
        let data = r#"{"title":"Sampling < 1 & > 0","steps":[
            {"title":"Sample","detail":"<script>alert(1)</script>"},
            {"title":"Compare","detail":"<img src=https://example.test/>"}
        ]}"#;
        let explainer = ConceptExplainer::parse(data)
            .ok_or_else(|| anyhow::anyhow!("expected a valid walkthrough"))?;
        let mut page = Vec::new();
        explainer.write_page(&mut page)?;
        let page = String::from_utf8(page)?;
        assert!(page.contains("<h1>Sampling &lt; 1 &amp; &gt; 0</h1>"));
        assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(page.contains("&lt;img src=https://example.test/&gt;"));
        assert!(!page.contains("<script>"));
        assert!(!page.contains("<img"));
        assert_eq!(page.matches("<details").count(), 2);
        assert_eq!(page.matches("name=\"walkthrough\" open").count(), 1);
        assert!(page.contains("default-src 'none'"));
        let reply = format!("A short answer.\n\n```ahead-explainer\n{data}\n```");
        assert_eq!(spoken_answer(&reply), "A short answer.");
        Ok(())
    }
}
