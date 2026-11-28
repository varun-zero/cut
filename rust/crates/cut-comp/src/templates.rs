//! Built-in clean-room gallery of 13 runnable, deterministic TSX composition templates.
//!
//! Every template's TSX source is loaded directly from `/templates/<id>/src/index.tsx` via
//! `include_str!` so the on-disk template repository, Studio gallery, `cut init`, and MCP
//! template tools share a single source of truth.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Summary metadata for a built-in template (returned by listings & Studio gallery browser).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateSummary {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub composition_id: String,
    pub entry_path: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_in_frames: u64,
}

/// Complete built-in template definition including runnable TSX source files and default props.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateInfo {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub composition_id: String,
    pub entry_path: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_in_frames: u64,
    pub default_props: Value,
    pub source_files: BTreeMap<String, String>,
}

impl TemplateInfo {
    #[must_use]
    pub fn summary(&self) -> TemplateSummary {
        TemplateSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            category: self.category.clone(),
            description: self.description.clone(),
            composition_id: self.composition_id.clone(),
            entry_path: self.entry_path.clone(),
            width: self.width,
            height: self.height,
            fps: self.fps,
            duration_in_frames: self.duration_in_frames,
        }
    }
}

struct TemplateSpec {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    description: &'static str,
    composition_id: &'static str,
    width: u32,
    height: u32,
    fps: u32,
    duration_in_frames: u64,
    tsx_source: &'static str,
}

const TEMPLATE_SPECS: &[TemplateSpec] = &[
    TemplateSpec {
        id: "tiktok-captions",
        name: "TikTok Captions",
        category: "Social",
        description: "Vertical 9:16 word-highlighted karaoke captions powered by parseSrt and createTikTokStyleCaptions.",
        composition_id: "TikTokCaptions",
        width: 1080,
        height: 1920,
        fps: 30,
        duration_in_frames: 90,
        tsx_source: include_str!("../../../../templates/tiktok-captions/src/index.tsx"),
    },
    TemplateSpec {
        id: "lower-thirds",
        name: "Lower Thirds",
        category: "Broadcast",
        description: "Spring-animated speaker lower third with direct-manipulation x/y prop handles.",
        composition_id: "LowerThirds",
        width: 1920,
        height: 1080,
        fps: 30,
        duration_in_frames: 90,
        tsx_source: include_str!("../../../../templates/lower-thirds/src/index.tsx"),
    },
    TemplateSpec {
        id: "subscribe-button",
        name: "Subscribe Button",
        category: "Creator",
        description: "Animated channel subscribe card with spring click state transition and Star shape.",
        composition_id: "SubscribeButton",
        width: 1920,
        height: 1080,
        fps: 30,
        duration_in_frames: 90,
        tsx_source: include_str!("../../../../templates/subscribe-button/src/index.tsx"),
    },
    TemplateSpec {
        id: "animated-charts",
        name: "Animated Charts",
        category: "Data",
        description: "Schema-driven spring bar chart with automatic peak highlighting.",
        composition_id: "AnimatedCharts",
        width: 1920,
        height: 1080,
        fps: 30,
        duration_in_frames: 120,
        tsx_source: include_str!("../../../../templates/animated-charts/src/index.tsx"),
    },
    TemplateSpec {
        id: "code-walkthrough",
        name: "Code Walkthrough",
        category: "Developer",
        description: "Line-by-line code reveal with active-line focus bar and blinking cursor.",
        composition_id: "CodeWalkthrough",
        width: 1920,
        height: 1080,
        fps: 30,
        duration_in_frames: 120,
        tsx_source: include_str!("../../../../templates/code-walkthrough/src/index.tsx"),
    },
    TemplateSpec {
        id: "news-broadcast",
        name: "News Broadcast",
        category: "Broadcast",
        description: "Live broadcast bug, breaking headline banner, and scrolling bottom ticker.",
        composition_id: "NewsBroadcast",
        width: 1920,
        height: 1080,
        fps: 30,
        duration_in_frames: 120,
        tsx_source: include_str!("../../../../templates/news-broadcast/src/index.tsx"),
    },
    TemplateSpec {
        id: "product-promo",
        name: "Product Promo",
        category: "Marketing",
        description: "Product launch hero with LightLeak atmosphere and staggered three-card feature reveal.",
        composition_id: "ProductPromo",
        width: 1920,
        height: 1080,
        fps: 30,
        duration_in_frames: 120,
        tsx_source: include_str!("../../../../templates/product-promo/src/index.tsx"),
    },
    TemplateSpec {
        id: "tweet-to-video",
        name: "Tweet to Video",
        category: "Social",
        description: "Square 1:1 social post card with animated engagement counters and spring entrance.",
        composition_id: "TweetToVideo",
        width: 1080,
        height: 1080,
        fps: 30,
        duration_in_frames: 90,
        tsx_source: include_str!("../../../../templates/tweet-to-video/src/index.tsx"),
    },
    TemplateSpec {
        id: "slideshow",
        name: "Slideshow",
        category: "Marketing",
        description: "Multi-slide showcase powered by TransitionSeries with slide, wipe, and fade transitions.",
        composition_id: "Slideshow",
        width: 1920,
        height: 1080,
        fps: 30,
        duration_in_frames: 105,
        tsx_source: include_str!("../../../../templates/slideshow/src/index.tsx"),
    },
    TemplateSpec {
        id: "audiogram",
        name: "Audiogram",
        category: "Audio",
        description: "Square podcast quote card with deterministic seeded waveform bars.",
        composition_id: "Audiogram",
        width: 1080,
        height: 1080,
        fps: 30,
        duration_in_frames: 120,
        tsx_source: include_str!("../../../../templates/audiogram/src/index.tsx"),
    },
    TemplateSpec {
        id: "music-visualizer",
        name: "Music Visualizer",
        category: "Audio",
        description: "Multi-band spectrum analyzer driven by deterministic 2D noise and harmonic envelopes.",
        composition_id: "MusicVisualizer",
        width: 1920,
        height: 1080,
        fps: 30,
        duration_in_frames: 120,
        tsx_source: include_str!("../../../../templates/music-visualizer/src/index.tsx"),
    },
    TemplateSpec {
        id: "podcast-clip",
        name: "Podcast Clip",
        category: "Audio",
        description: "Vertical 9:16 split-speaker podcast highlight clip with active speaker highlight and word captions.",
        composition_id: "PodcastClip",
        width: 1080,
        height: 1920,
        fps: 30,
        duration_in_frames: 90,
        tsx_source: include_str!("../../../../templates/podcast-clip/src/index.tsx"),
    },
    TemplateSpec {
        id: "metrics-dashboard",
        name: "Metrics Dashboard",
        category: "Data",
        description: "Animated KPI counter deck with spring-driven values and progress bars.",
        composition_id: "MetricsDashboard",
        width: 1920,
        height: 1080,
        fps: 30,
        duration_in_frames: 120,
        tsx_source: include_str!("../../../../templates/metrics-dashboard/src/index.tsx"),
    },
];

/// Returns all 13 built-in clean-room templates in deterministic order.
#[must_use]
pub fn builtin_templates() -> Vec<TemplateInfo> {
    TEMPLATE_SPECS
        .iter()
        .map(|spec| {
            let mut source_files = BTreeMap::new();
            source_files.insert("src/index.tsx".to_string(), spec.tsx_source.to_string());
            TemplateInfo {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                category: spec.category.to_string(),
                description: spec.description.to_string(),
                composition_id: spec.composition_id.to_string(),
                entry_path: "src/index.tsx".to_string(),
                width: spec.width,
                height: spec.height,
                fps: spec.fps,
                duration_in_frames: spec.duration_in_frames,
                default_props: json!({}),
                source_files,
            }
        })
        .collect()
}

/// Returns lightweight summaries of all 13 built-in templates.
#[must_use]
pub fn list_template_summaries() -> Vec<TemplateSummary> {
    builtin_templates()
        .into_iter()
        .map(|t| t.summary())
        .collect()
}

/// Looks up a built-in template by slug ID (case-insensitive, supporting hyphen/underscore aliases).
#[must_use]
pub fn get_template(id: &str) -> Option<TemplateInfo> {
    let normalized = id.trim().to_ascii_lowercase().replace('_', "-");
    let canonical = match normalized.as_str() {
        "shorts-captions" | "tiktok" => "tiktok-captions",
        "product-demo" | "promo" => "product-promo",
        "data-viz" | "charts" => "animated-charts",
        "lower-third" => "lower-thirds",
        "subscribe" => "subscribe-button",
        "code" => "code-walkthrough",
        "news" => "news-broadcast",
        "tweet" => "tweet-to-video",
        "podcast" => "podcast-clip",
        "metrics" => "metrics-dashboard",
        other => other,
    };
    builtin_templates()
        .into_iter()
        .find(|t| t.id == canonical)
}
