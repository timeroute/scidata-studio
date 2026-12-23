use data_core::DimensionSelection;
use serde::{Deserialize, Serialize};

use crate::{AxisSpec, Colormap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlotKind {
    Line,
    Heatmap,
    Scatter,
    Contour,
}

impl PlotKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Heatmap => "Heatmap",
            Self::Scatter => "Scatter",
            Self::Contour => "Contour",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlotStyle {
    pub title: String,
    pub line_color: [u8; 4],
    pub line_width: f32,
    pub background: [u8; 4],
    pub grid: bool,
    pub colormap: String,
}

impl Default for PlotStyle {
    fn default() -> Self {
        Self {
            title: String::new(),
            line_color: [79, 195, 247, 255],
            line_width: 2.0,
            background: [18, 22, 28, 255],
            grid: true,
            colormap: "viridis".into(),
        }
    }
}

/// Serializable plot configuration separated from live data arrays.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlotDocument {
    pub id: String,
    pub kind: PlotKind,
    pub dataset_id: String,
    pub variable: String,
    pub selection: DimensionSelection,
    pub x_axis: AxisSpec,
    pub y_axis: AxisSpec,
    pub style: PlotStyle,
    pub time_index: usize,
    /// Remembered free axis for 1D plots so time stepping does not clear it.
    pub x_dim: Option<String>,
    /// Series drawn on X for line/scatter plots. Defaults to [`Self::x_dim`].
    #[serde(default)]
    pub x_source: Option<String>,
    /// Series drawn on Y for line/scatter plots. Defaults to [`Self::variable`].
    #[serde(default)]
    pub y_source: Option<String>,
    pub vmin: Option<f64>,
    pub vmax: Option<f64>,
    /// Optional U/V variable names for a quiver / vector overlay on heatmaps.
    #[serde(default)]
    pub vector_uv: Option<(String, String)>,
}

impl PlotDocument {
    pub fn new_heatmap(
        id: impl Into<String>,
        dataset_id: impl Into<String>,
        variable: impl Into<String>,
        selection: DimensionSelection,
    ) -> Self {
        let variable = variable.into();
        Self {
            id: id.into(),
            kind: PlotKind::Heatmap,
            dataset_id: dataset_id.into(),
            variable: variable.clone(),
            selection,
            x_axis: AxisSpec::auto("X"),
            y_axis: AxisSpec::auto("Y"),
            style: PlotStyle {
                title: variable,
                ..PlotStyle::default()
            },
            time_index: 0,
            x_dim: None,
            x_source: None,
            y_source: None,
            vmin: None,
            vmax: None,
            vector_uv: None,
        }
    }

    pub fn new_line(
        id: impl Into<String>,
        dataset_id: impl Into<String>,
        variable: impl Into<String>,
        selection: DimensionSelection,
    ) -> Self {
        let variable = variable.into();
        let x_dim = selection
            .dims
            .iter()
            .find(|(_, sel)| !sel.reduces())
            .map(|(name, _)| name.clone());
        let x_label = x_dim.clone().unwrap_or_else(|| "Index".into());
        Self {
            id: id.into(),
            kind: PlotKind::Line,
            dataset_id: dataset_id.into(),
            variable: variable.clone(),
            selection,
            x_axis: AxisSpec::auto(x_label),
            y_axis: AxisSpec::auto(variable.clone()),
            style: PlotStyle {
                title: variable.clone(),
                ..PlotStyle::default()
            },
            time_index: 0,
            x_source: x_dim.clone(),
            y_source: Some(variable),
            x_dim,
            vmin: None,
            vmax: None,
            vector_uv: None,
        }
    }

    pub fn colormap(&self) -> Colormap {
        Colormap::by_name(&self.style.colormap)
    }
}
