use gpui::{prelude::*, *};
use std::borrow::Cow;

pub struct Symbols;
impl AssetSource for Symbols {
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let d = match path {
            "wave" => "M3 10v4 M6 6v12 M9 8v8 M12 2v20 M15 8v8 M18 5v14 M21 10v4",
            "terminal" => "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2Z M6 8l3 2-3 2 M11 13h4",
            "folder" | "selected" => {
                "M3 4h6l2 2h9q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V6q0-2 1-2Z M3 9h18"
            }
            "keyboard" => {
                "M2 5h20q1 0 1 2v10q0 2-1 2H2q-1 0-1-2V7q0-2 1-2Z M4 9h.2 M8 9h.2 M12 9h.2 M16 9h.2 M20 9h.2 M4 12h.2 M8 12h.2 M12 12h.2 M16 12h.2 M20 12h.2 M7 15.5h10"
            }
            "clean" => "M3 7a4 4 0 1 0 8 0 4 4 0 1 0-8 0 M5 7h4 M14 5h7 M14 10h5 M3 15h18 M3 20h18",
            "mic" => {
                "M9 5a3 3 0 1 1 6 0v7a3 3 0 0 1-6 0Z M5 11v1a7 7 0 0 0 14 0v-1 M12 19v3 M8 22h8"
            }
            "cursor" => "M7 2v17l4-4 3 7 2-1-3-7h6Z",
            "command" => "M8 8V5a3 3 0 1 0-3 3h14a3 3 0 1 0-3-3v14a3 3 0 1 0 3-3H5a3 3 0 1 0 3 3Z",
            "search" => "M16 16l5 5 M18 10.5a7.5 7.5 0 1 0-15 0 7.5 7.5 0 1 0 15 0",
            "file" => "M6 2h8l6 6v12q0 2-2 2H6q-2 0-2-2V4q0-2 2-2Z M13 2v7h7 M8 13h8 M8 17h8",
            "quote" => {
                "M7 4C1 4 1 12 5 10A2 2 0 0 0 3 7 M13 4C7 4 7 12 11 10a2 2 0 0 0-2-3 M16 5h5 M16 10h5 M3 15h18 M3 20h18"
            }
            "lock" | "locked" => {
                "M7 10V7a5 5 0 0 1 10 0v3 M6 10h12q2 0 2 2v8q0 2-2 2H6q-2 0-2-2v-8q0-2 2-2Z"
            }
            "refresh" => "M12 5a8 8 0 1 0 7 4 M10 1l4 4-4 4",
            "check" => "M4 12l6 7L20 5",
            "close" => "M5 5l14 14M19 5 5 19",
            "select" => "M6 9l6-6 6 6 M6 15l6 6 6-6",
            "up" => "M5 15l7-7 7 7",
            "down" => "M5 9l7 7 7-7",
            "type" => "M2 18 7 6l5 12 M4 14h6 M15 2h7 M18.5 2v20 M15 22h7",
            "warning" => "M10 4q2-3 4 0l8 15q1 2-2 2H4q-3 0-2-2Z M12 9v5 M12 17v.4",
            _ => return Ok(None),
        };
        let fill = if matches!(path, "cursor" | "selected" | "locked") {
            "black"
        } else {
            "none"
        };
        let width = if matches!(path, "check" | "close" | "select" | "up" | "down") {
            3.3
        } else {
            1.55
        };
        Ok(Some(Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{d}" fill="{fill}" stroke="black" stroke-width="{width}" stroke-linejoin="round" stroke-linecap="round"/></svg>"#).into_bytes())))
    }
}
pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(name)
        .size(px(size))
        .flex_shrink_0()
        .text_color(rgb(color))
}
