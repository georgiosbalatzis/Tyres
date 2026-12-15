use crate::domain::derived_metrics::{CORNERS, Corner, DerivedView, heat_colour};
use crate::domain::schema::TrackShape;

use super::html::escape_html;
use super::strings::{PAGE_CAR_PLAN, PAGE_NO_OUTLINE, PAGE_NO_OUTLINE_ARIA, page_circuit_outline};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackPathD {
    pub d: String,
    pub view_box: String,
}

pub fn track_path_d(track: &TrackShape, size: f64) -> TrackPathD {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &[x, y] in &track.points {
        if x < min_x {
            min_x = x;
        }
        if x > max_x {
            max_x = x;
        }
        if y < min_y {
            min_y = y;
        }
        if y > max_y {
            max_y = y;
        }
    }
    let span = (max_x - min_x).max(max_y - min_y);
    let s = size / span;
    let pts: Vec<String> = track
        .points
        .iter()
        .map(|&[x, y]| format!("{:.1} {:.1}", (x - min_x) * s, (max_y - y) * s))
        .collect();
    let w = ((max_x - min_x) * s).round();
    let h = ((max_y - min_y) * s).round();
    let pad = size * 0.06;
    TrackPathD {
        d: format!("M{}Z", pts.join("L")),
        view_box: format!("{} {} {} {}", -pad, -pad, w + pad * 2.0, h + pad * 2.0),
    }
}

pub fn circuit_svg(track: Option<&TrackShape>, name: Option<&str>, label: Option<&str>) -> String {
    let Some(track) = track else {
        return format!(
            r#"<div class="plate" role="img" aria-label="{}"><p>{}</p></div>"#,
            escape_html(PAGE_NO_OUTLINE_ARIA),
            escape_html(PAGE_NO_OUTLINE)
        );
    };
    let aria = label
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| page_circuit_outline(name));
    let p = track_path_d(track, 1000.0);
    format!(
        r#"<svg class="fallback-circuit" viewBox="{}" role="img" aria-label="{}"><path d="{}" class="track-casing" /><path d="{}" class="track-line" pathLength="1" /></svg>"#,
        escape_html(&p.view_box),
        escape_html(&aria),
        escape_html(&p.d),
        escape_html(&p.d)
    )
}

fn tyre_rect(c: Corner) -> (i32, i32, i32, i32) {
    match c {
        Corner::FL => (22, 92, 40, 72),
        Corner::FR => (178, 92, 40, 72),
        Corner::RL => (18, 330, 46, 84),
        Corner::RR => (176, 330, 46, 84),
    }
}

pub fn car_plan_svg(view: Option<&DerivedView>, label: Option<&str>) -> String {
    let aria = label.unwrap_or(PAGE_CAR_PLAN);
    let mut tyres = String::new();
    for c in CORNERS {
        let (x, y, w, h) = tyre_rect(c);
        let fill = heat_colour(view.and_then(|v| v.corners.get(c).intensity));
        tyres.push_str(&format!(
            r#"<rect class="plan-tyre" data-corner="{}" x="{x}" y="{y}" width="{w}" height="{h}" rx="7" fill="{}" />"#,
            c.as_str(),
            escape_html(&fill)
        ));
    }
    format!(
        r#"<svg class="fallback-car" viewBox="0 0 240 470" role="img" aria-label="{}"><g class="plan-body"><path d="M36 44h168v14H36z" /><path d="M112 28h16l6 150h-28z" /><path d="M100 178h40l14 70 26 16v66l-26 22-10 58h-44l-10-58-26-22v-66l26-16z" /><path d="M66 270h108v48H66z" opacity=".55" /><path d="M46 436h148v20H46z" /><path d="M108 190a12 12 0 0 1 24 0v34h-24z" class="plan-cockpit" /></g>{tyres}</svg>"#,
        escape_html(aria)
    )
}
