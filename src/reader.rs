//! Reading view: one chapter at a time, rendered from core's text blocks.
//!
//! No web view and no HTML parsing here — `epub::text` in core already turned
//! the XHTML into blocks with styled runs, so this file only decides how a
//! heading, a paragraph and a quote look.

use gpui::prelude::*;
use gpui::{IntoElement, SharedString, div, px, rgb};

use incipit::epub::text::{Block, BlockKind, Run};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Day,
    Sepia,
    Night,
}

impl Theme {
    pub fn next(self) -> Self {
        match self {
            Theme::Day => Theme::Sepia,
            Theme::Sepia => Theme::Night,
            Theme::Night => Theme::Day,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Theme::Day => "Day",
            Theme::Sepia => "Sepia",
            Theme::Night => "Night",
        }
    }

    pub fn background(self) -> gpui::Rgba {
        match self {
            Theme::Day => rgb(0xffffff),
            Theme::Sepia => rgb(0xf5efdc),
            Theme::Night => rgb(0x121214),
        }
    }

    pub fn foreground(self) -> gpui::Rgba {
        match self {
            Theme::Day => rgb(0x1f1f1f),
            Theme::Sepia => rgb(0x473a24),
            Theme::Night => rgb(0xd1d1d6),
        }
    }

    pub fn rule(self) -> gpui::Rgba {
        match self {
            Theme::Day => rgb(0xd4d4d8),
            Theme::Sepia => rgb(0xd8cba8),
            Theme::Night => rgb(0x2e2e34),
        }
    }

    pub fn muted(self) -> gpui::Rgba {
        match self {
            Theme::Day => rgb(0x6b6b70),
            Theme::Sepia => rgb(0x7a6a4a),
            Theme::Night => rgb(0x8a8a92),
        }
    }
}

/// Everything the reading view draws for one chapter.
pub struct Chapter {
    pub title: String,
    pub blocks: Vec<Block>,
}

pub fn render_chapter(chapter: &Chapter, theme: Theme, text_size: f32) -> impl IntoElement {
    let foreground = theme.foreground();
    let muted = theme.muted();

    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(text_size * 0.72))
        .max_w(px(720.0))
        .mx_auto()
        .px(px(32.0))
        .py(px(24.0));

    for block in &chapter.blocks {
        match block.kind {
            BlockKind::Rule => {
                body = body.child(
                    div()
                        .h(px(1.0))
                        .w_full()
                        .my(px(text_size * 0.4))
                        .bg(theme.rule()),
                );
            }

            kind => {
                let mut paragraph = div().flex().flex_row().flex_wrap();

                for run in &block.runs {
                    paragraph = paragraph.child(render_run(run, kind, theme, text_size));
                }

                body = body.child(paragraph);
            }
        }
    }

    div()
        .id("chapter-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .overflow_y_scroll()
        .bg(theme.background())
        .text_color(foreground)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(text_size * 0.9))
                .max_w(px(720.0))
                .mx_auto()
                .px(px(32.0))
                .pt(px(32.0))
                .child(
                    div()
                        .text_size(px(text_size * 0.85))
                        .text_color(muted)
                        .child(SharedString::from(chapter.title.clone())),
                ),
        )
        .child(body)
}

fn render_run(run: &Run, kind: BlockKind, theme: Theme, text_size: f32) -> impl IntoElement {
    let (size, weight) = match kind {
        BlockKind::Heading1 => (text_size * 1.6, gpui::FontWeight::SEMIBOLD),
        BlockKind::Heading2 => (text_size * 1.35, gpui::FontWeight::SEMIBOLD),
        BlockKind::Heading3 | BlockKind::Heading4 => (text_size * 1.15, gpui::FontWeight::MEDIUM),
        BlockKind::Preformatted => (text_size * 0.92, gpui::FontWeight::NORMAL),
        _ => (text_size, gpui::FontWeight::NORMAL),
    };

    let weight = if run.bold {
        gpui::FontWeight::BOLD
    } else {
        weight
    };

    let mut element = div()
        .text_size(px(size))
        .font_weight(weight)
        .text_color(theme.foreground())
        .child(SharedString::from(run.text.clone()));

    if run.italic {
        element = element.italic();
    }

    if run.monospace {
        element = element.font_family("Menlo");
    }

    if kind == BlockKind::Quote {
        element = element.text_color(theme.muted());
    }

    element
}

/// Runs inside a paragraph, with a hanging indent for quotes.
pub fn quote_offset(kind: BlockKind) -> f32 {
    match kind {
        BlockKind::Quote => 20.0,
        _ => 0.0,
    }
}
